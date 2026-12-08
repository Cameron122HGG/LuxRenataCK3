"""Lux Renata Title History Editor: data model (2026-11-22).

Builds on the Title Set Workbench model (title_set_app/model.py: landed titles, title history, loc) and adds
characters, province culture/faith, region rasters, holder/liege state at a date, and safe writes into
history/titles and history/characters.

Writing rules (memory: title-history-ages, county-holder-zero, hyphen-county-keys):
  * one block per title: entries go into the title's existing block; a title with two blocks is refused;
  * counties live in the Age 1 region files, higher titles in their rulers' file (new blocks only when a title has none);
  * a landed county can't get `holder = 0`;
  * keys may contain hyphens, so every key pattern is [\\w-]+ (plus ' for a few titles);
  * each file keeps its BOM and CRLF state; every written file is backed up first.
"""
import difflib
import hashlib
import json
import math
import os
import random
import re
import shutil
import sys
import threading
import time
from collections import Counter, defaultdict
from bisect import bisect_right

HERE = os.path.dirname(os.path.abspath(__file__))


def _workspace():
    """The LR workspace (tools/ + title_set_app/), for the title-set generators. LR 2026-12-08: the editor can also run
    from a copy in the mod's Stuff folder; then LR_WORKSPACE, or Cameron's E: workspace if this PC has it, is used."""
    for c in (os.environ.get('LR_WORKSPACE'), os.path.dirname(HERE), r'E:/Lux Renata Backup/Lux Renata 936'):
        if c and os.path.isdir(os.path.join(c, 'tools')) and os.path.isdir(os.path.join(c, 'title_set_app')):
            return c
    return None


WORKSPACE = _workspace()
ROOT = WORKSPACE or os.path.dirname(HERE)
_LIB = os.path.join(HERE, 'lib')   # a copy bundles title_set_app's model.py and pdx.py here
sys.path.insert(0, _LIB if os.path.isfile(os.path.join(_LIB, 'model.py')) else os.path.join(ROOT, 'title_set_app'))
import model as M  # noqa: E402
import pdx  # noqa: E402

MOD = M.MOD
CACHE = os.path.join(HERE, 'cache')
BACKUPS = os.path.join(HERE, 'backups')
LOG = os.path.join(HERE, 'edit_log.jsonl')
FILLER_FILE = 'history/characters/LR_editor_filler_lords.txt'
FIELDS = ('holder', 'liege', 'de_jure_liege')
DATE_RE = re.compile(r'^\d+\.\d+\.\d+$')
KEY_RE = re.compile(r"^[\w\-']+$")
TIER_ORDER = M.TIER_ORDER
MAX_SIDE = 3200   # longest side of a region image, in pixels
BOOKMARKS = [((5936, 1, 1), '936'), ((6020, 1, 1), '1020'), ((6066, 1, 1), '1066')]
PRIMORDIAL = (100, 1, 1)
ERA_SHORT = {'Medieval (West)': 'Medieval West', 'Medieval (East)': 'Medieval East',
             '936 / Warlord (Latin West, Greek East)': 'Warlord West/East',
             'Warlord (Near East, North, Africa)': 'Warlord NE/N/Afr', 'Warlord (rest)': 'Warlord rest'}


# Display names of the title tiers (key prefix b_ c_ d_ k_ e_ h_). Lux Renata: e_ = great kingdom, h_ = empire.
# Editable in the page ("Tier names"); saved to tier_names.json so a shared copy can use its own words.
TIER_NAMES_FILE = os.path.join(HERE, 'tier_names.json')
TIER_DEFAULTS = {
    'b': {'one': 'Barony', 'many': 'Baronies'}, 'c': {'one': 'County', 'many': 'Counties'},
    'd': {'one': 'Duchy', 'many': 'Duchies'}, 'k': {'one': 'Kingdom', 'many': 'Kingdoms'},
    'e': {'one': 'Great kingdom', 'many': 'Great kingdoms'}, 'h': {'one': 'Empire', 'many': 'Empires'},
}


def tier_names():
    out = {k: dict(v) for k, v in TIER_DEFAULTS.items()}
    try:
        saved = json.load(open(TIER_NAMES_FILE, encoding='utf-8'))
        for k, v in saved.items():
            if k in out and isinstance(v, dict):
                for f in ('one', 'many'):
                    if isinstance(v.get(f), str) and v[f].strip():
                        out[k][f] = v[f].strip()[:40]
    except (OSError, ValueError):
        pass
    return out


def save_tier_names(d):
    """Saves the tiers that differ from the defaults; an empty dict resets to the defaults."""
    clean = {}
    for k, v in (d or {}).items():
        if k in TIER_DEFAULTS and isinstance(v, dict):
            e = {f: str(v[f]).strip()[:40] for f in ('one', 'many') if str(v.get(f, '')).strip()
                 and str(v[f]).strip() != TIER_DEFAULTS[k][f]}
            if e:
                clean[k] = e
    if clean:
        json.dump(clean, open(TIER_NAMES_FILE, 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
    elif os.path.exists(TIER_NAMES_FILE):
        os.remove(TIER_NAMES_FILE)
    return tier_names()


def eras():
    """De jure layer dates (workbench ERAS) plus the bookmarks, without repeats."""
    bm = {d for d, _n in BOOKMARKS}
    out = [{'date': dstr(d), 'name': n, 'short': ERA_SHORT.get(n, n)} for d, n in M.ERAS if d not in bm]
    out += [{'date': dstr(d), 'name': f'{n} bookmark', 'short': n, 'bookmark': True} for d, n in BOOKMARKS]
    # the Primordial era (the base list) opens at 100.1.1, so characters there can have a sensible age
    out.insert(0, {'date': dstr(PRIMORDIAL), 'name': 'Primordial', 'short': 'Primordial'})
    return out

_lock = threading.RLock()


def dstr(d):
    return f'{d[0]}.{d[1]}.{d[2]}'


def pdate(s):
    p = [int(x) for x in str(s).split('.')]
    while len(p) < 3:
        p.append(1)
    return tuple(p[:3])


_m, _m_check = None, 0
# Seconds between checks of the mod's file signature. 0 (scripts, the default) checks on every call, so a script that
# writes landed titles and then plans history sees them; server.py sets 3 so a page's many calls stay fast.
# Writes made through this module (apply, undo) call invalidate(), so even the server re-reads at once after them.
THROTTLE = 0


def invalidate():
    """Make the next model() / chars() call re-check the files (after a write by the editor or a generator)."""
    global _m_check, _chars_check
    _m_check = 0
    _chars_check = 0


_pinned = 0  # > 0 while a plan/apply runs: it checks the files once at the start, then reuses that model


def pinned(fn):
    """Decorator: check the files once (model(), chars()) when fn starts, then reuse them for the whole call. Keeps
    THROTTLE = 0 (scripts) from re-scanning the folders on each of the thousands of model()/chars() calls inside one
    request (2026-11-24)."""
    import functools

    @functools.wraps(fn)
    def wrap(*a, **kw):
        global _pinned
        model()
        chars()
        with _lock:
            _pinned += 1
        try:
            return fn(*a, **kw)
        finally:
            with _lock:
                _pinned -= 1
    return wrap


def model(force=False):
    """The workbench model; the file signature is checked at most every THROTTLE seconds."""
    global _m, _m_check
    with _lock:
        if _pinned and _m is not None and not force:
            return _m
        now = time.time()
        if force or _m is None or now - _m_check >= THROTTLE:
            _m = M.get(force=force)
            _m_check = now
        return _m


def parse_errors():
    """Brace problems and unparseable files in landed titles, title history and scripted triggers: [(file, line, msg)]."""
    return list(model().parse_errors)


# ---------------------------------------------------------------- characters
class Chars:
    def __init__(self):
        t0 = time.time()
        self.c = {}           # id -> dict
        self.by_file = defaultdict(list)
        self.dyn = {}         # dynasty / house key -> display name
        m = model()
        for sub in ('common/dynasties', 'common/dynasty_houses'):
            for p in M._walk(MOD, sub):
                try:
                    nodes = pdx.parse(pdx.read(p))
                except Exception:
                    continue
                for n in nodes:
                    if n.key and n.is_block:
                        nm = next((x.value for x in n.value if x.key == 'name' and not x.is_block), None)
                        if nm:
                            self.dyn[n.key] = m.name(nm) or nm.replace('dynn_', '').replace('_', ' ')
        for p in sorted(M._walk(MOD, 'history/characters')):
            r = M.rel(p)
            try:
                nodes = pdx.parse(pdx.read(p))
            except Exception:
                continue
            for n in nodes:
                if not (n.key and n.is_block):
                    continue
                ch = {'id': n.key, 'file': r, 'line': n.line, 'name': None, 'dynasty': None, 'culture': None,
                      'faith': None, 'female': False, 'birth': None, 'death': None}
                for f in n.value:
                    k = f.key
                    if k == 'name' and not f.is_block:
                        ch['name'] = f.value
                    elif k in ('dynasty', 'dynasty_house') and not f.is_block:
                        ch['dynasty'] = ch['dynasty'] or f.value
                    elif k == 'culture' and not f.is_block:
                        ch['culture'] = f.value
                    elif k in ('rite', 'faith', 'religion') and not f.is_block:
                        ch['faith'] = f.value
                    elif k == 'female' and f.value == 'yes':
                        ch['female'] = True
                    elif k and f.is_block and DATE_RE.match(k):
                        for g in f.value:
                            if g.key == 'birth' and ch['birth'] is None:
                                ch['birth'] = pdx.as_date(k)
                            elif g.key == 'death' and ch['death'] is None:
                                ch['death'] = pdx.as_date(k)
                self.c[n.key] = ch
                self.by_file[r].append(n.key)
        self.seconds = round(time.time() - t0, 1)

    def label(self, cid):
        ch = self.c.get(cid)
        if not ch:
            return None
        nm = ch['name'] or cid
        nm = model().name(nm) or nm
        if ch['dynasty']:
            dn = self.dyn.get(ch['dynasty'])
            if dn:
                nm = f'{nm} {dn}' if dn.lower().startswith(('of ', 'de ', 'von ', 'al-')) or ' ' in dn else f'{nm} of {dn}'
        return nm

    def status(self, cid, date):
        """'' alive, 'dead', 'unborn', 'missing'."""
        ch = self.c.get(cid)
        if not ch:
            return 'missing'
        if ch['birth'] and ch['birth'] > date:
            return 'unborn'
        if ch['death'] and ch['death'] <= date:
            return 'dead'
        return ''

    def brief(self, cid, date=None):
        ch = self.c.get(cid)
        if not ch:
            return {'id': cid, 'name': None, 'status': 'missing'}
        return {'id': cid, 'name': self.label(cid), 'culture': ch['culture'], 'faith': ch['faith'],
                'birth': dstr(ch['birth']) if ch['birth'] else None, 'death': dstr(ch['death']) if ch['death'] else None,
                'female': ch['female'], 'file': ch['file'], 'line': ch['line'],
                'status': self.status(cid, date) if date else ''}


_chars, _chars_sig, _chars_check = None, None, 0


def _sig_dir(sub):
    out = []
    for p in M._walk(MOD, sub):
        try:
            out.append((p, os.path.getmtime(p)))
        except OSError:
            pass
    return hash(tuple(sorted(out)))


def chars(force=False):
    global _chars, _chars_sig, _chars_check
    with _lock:
        if _pinned and _chars is not None and not force:
            return _chars
        now = time.time()
        if _chars is not None and not force and now - _chars_check < THROTTLE:
            return _chars
        _chars_check = now
        s = (_sig_dir('history/characters'), _sig_dir('common/dynasties'))
        if force or _chars is None or s != _chars_sig:
            _chars = Chars()
            _chars_sig = s
        return _chars


# ---------------------------------------------------------------- provinces (culture / faith at a date)
_prov = None


_prov_src = None


def provinces():
    """pid -> [(date, 'culture'|'faith', value)]. Since 2026-12-05 read from provinces_edit (full province history,
    refreshed when a province file changes)."""
    global _prov, _prov_src
    import provinces_edit as PE
    with _lock:
        d = PE.data()
        if _prov is not None and _prov_src is d:
            return _prov
        _prov = PE.legacy()
        _prov_src = d
        return _prov


def county_capital_province(key):
    m = model()
    t = m.titles.get(key)
    if not t:
        return None
    stack = list(t.children)
    while stack:
        c = stack.pop(0)
        ct = m.titles.get(c)
        if ct and ct.tier == 'b' and ct.province is not None:
            return ct.province
    return None


def county_culture_faith(key, date):
    pid = county_capital_province(key)
    cul = fai = None
    for d, f, v in provinces().get(pid, ()):
        if d > date:
            break
        if f == 'culture':
            cul = v
        else:
            fai = v
    return cul, fai


# ---------------------------------------------------------------- state at a date
class Timeline:
    """Per-title sorted (date, value) lists for holder and liege, built once per model."""

    def __init__(self, m):
        self.m = m
        self.h, self.l = {}, {}
        for k, v in m.hist.items():
            hs = [(d, val) for d, f, val, _fi, _li in v if f == 'holder']
            ls = [(d, val) for d, f, val, _fi, _li in v if f == 'liege']
            if hs:
                self.h[k] = ([x[0] for x in hs], [x[1] for x in hs])
            if ls:
                self.l[k] = ([x[0] for x in ls], [x[1] for x in ls])

    @staticmethod
    def _at(tl, date):
        if not tl:
            return None
        i = bisect_right(tl[0], date)
        if i == 0:
            return None
        v = tl[1][i - 1]
        return None if v == '0' else v

    def holder(self, key, date):
        return self._at(self.h.get(key), date)

    def liege(self, key, date):
        return self._at(self.l.get(key), date)


_tl, _tl_model = None, None


def timeline():
    global _tl, _tl_model
    m = model()
    with _lock:
        if _tl_model is not m:
            _tl, _tl_model = Timeline(m), m
        return _tl


class State:
    """Who holds what at one date: holders, primary titles, liege titles, realm tops."""

    def __init__(self, date):
        self.date = date
        self.m, self.tl, self.ch = model(), timeline(), chars()
        self.holder = {}
        self.held = defaultdict(list)
        for k in self.tl.h:
            h = self.tl.holder(k, date)
            if h:
                self.holder[k] = h
                self.held[h].append(k)
        self._primary = {}

    def primary(self, cid):
        if cid in self._primary:
            return self._primary[cid]
        ts = self.held.get(cid, [])
        best = None
        if ts:
            best = max(ts, key=lambda k: (TIER_ORDER.get(k[0], 0), self.tl.liege(k, self.date) is not None, k))
        self._primary[cid] = best
        return best

    def liege_title(self, title):
        """Liege title of `title`'s holder: liege of their primary title, else of any title they hold."""
        cid = self.holder.get(title)
        if not cid:
            return self.tl.liege(title, self.date)
        p = self.primary(cid)
        cand = [p] + [t for t in self.held[cid] if t != p]
        for t in cand:
            lg = self.tl.liege(t, self.date)
            if lg and self.holder.get(lg) and self.holder.get(lg) != cid:
                return lg
        return None

    def ruler_title(self, title):
        cid = self.holder.get(title)
        return self.primary(cid) if cid else None

    def realm_chain(self, title):
        """[holder's primary title, its liege's primary title, ... top]; [] when the title is unheld."""
        cur = self.ruler_title(title)
        if not cur:
            return []
        out = [cur]
        for _ in range(12):
            lg = self.liege_title(cur)
            if not lg:
                break
            nxt = self.ruler_title(lg) or lg
            if nxt in out:
                break
            out.append(nxt)
            cur = nxt
        return out

    def top(self, title):
        cur = self.ruler_title(title) or title
        seen = {cur}
        for _ in range(12):
            lg = self.liege_title(cur)
            if not lg or lg in seen:
                break
            nxt = self.ruler_title(lg) or lg
            if nxt in seen:
                break
            seen.add(nxt)
            cur = nxt
        return cur


# ---------------------------------------------------------------- regions
_raster = None


def raster():
    """Full-resolution province-id raster (uint16), cached as .npy."""
    global _raster
    import numpy as np
    from PIL import Image
    with _lock:
        if _raster is not None:
            return _raster
        os.makedirs(CACHE, exist_ok=True)
        png = os.path.join(MOD, 'map_data', 'provinces.png')
        defs = os.path.join(MOD, 'map_data', 'definition.csv')
        key = hashlib.md5(f'{os.path.getmtime(png)}{os.path.getmtime(defs)}'.encode()).hexdigest()[:10]
        cpath = os.path.join(CACHE, f'pids_{key}.npy')
        if os.path.exists(cpath):
            _raster = np.load(cpath)
            return _raster
        for old in os.listdir(CACHE):
            if old.startswith('pids_'):
                os.remove(os.path.join(CACHE, old))
        a = np.asarray(Image.open(png).convert('RGB')).astype(np.int32)
        rgb = (a[..., 0] << 16) | (a[..., 1] << 8) | a[..., 2]
        del a
        lut = {}
        with open(defs, encoding='utf-8-sig', errors='replace') as f:
            for line in f:
                p = line.split(';')
                if len(p) >= 4 and p[0].strip().isdigit():
                    try:
                        lut[(int(p[1]) << 16) | (int(p[2]) << 8) | int(p[3])] = int(p[0])
                    except ValueError:
                        pass
        keys = np.array(sorted(lut), dtype=np.int32)
        vals = np.array([lut[k] for k in sorted(lut)], dtype=np.int32)
        pos = np.clip(np.searchsorted(keys, rgb), 0, len(keys) - 1)
        ids = np.where(keys[pos] == rgb, vals[pos], 0).astype(np.uint16)
        np.save(cpath, ids)
        _raster = ids
        return ids


def sea_waste():
    t = open(os.path.join(MOD, 'map_data', 'default.map'), encoding='utf-8-sig', errors='replace').read()
    sea, waste = set(), set()
    for kind, mode, body in re.findall(r'^\s*(\w+)\s*=\s*(RANGE|LIST)\s*\{([^}]*)\}', t, re.M):
        nums = [int(x) for x in body.split()]
        ids = range(nums[0], nums[1] + 1) if mode == 'RANGE' else nums
        if kind in ('sea_zones', 'lakes', 'river_provinces', 'impassable_seas'):
            sea.update(ids)
        elif kind == 'impassable_mountains':
            waste.update(ids)
    return sea, waste


def frankish_counties():
    out = set()
    for f in ('frankish_sets_counties.json', 'german_set_counties.json'):
        p = os.path.join(ROOT, 'tools', f)
        if os.path.exists(p):
            out.update(json.load(open(p, encoding='utf-8')))
    return out


def counties_under(title, date):
    m = model()
    out = set()
    for k, t in m.titles.items():
        if t.tier != 'c':
            continue
        for lg, _src in m.chain_at(k, date):
            if lg == title:
                out.add(k)
                break
    return out


REGION_DATE = (6066, 1, 1)


def region_list():
    """Preset regions: the Frankish world, the world, and every hegemony/empire de jure at 1066 with 15+ counties."""
    m = model()
    cnt = Counter()
    for k, t in m.titles.items():
        if t.tier == 'c':
            for lg, _ in m.chain_at(k, REGION_DATE):
                if lg[0] in 'eh':
                    cnt[lg] += 1
    out = [{'id': 'world', 'name': 'Whole map (reduced detail)', 'group': 'Focus'},
           {'id': 'frankish', 'name': 'The Frankish world', 'group': 'Focus'}]
    for rid, name in geo_presets():
        try:
            n = len(geo_counties(rid[4:]))
        except ValueError:
            continue
        out.append({'id': rid, 'name': name, 'n': n, 'group': 'Focus'})
    for k, n in sorted(cnt.items(), key=lambda x: (x[0][0] != 'h', m.name(x[0]) or x[0])):
        if n >= 15:
            out.append({'id': 'title:' + k, 'name': f'{m.name(k) or k}', 'key': k, 'n': n,
                        'group': tier_names()[k[0]]['many'] + ' (de jure 1066)'})
    return out


# Regions made of the mod's geographical regions (map_data/geographical_regions): "geo:a+b" joins several.
# World presets are read from the mod's situations: each one's sub_regions, as a whole and one by one, so they
# follow LR_roman_world.txt (West/East) and LR_hellenistic_world.txt (six sub-regions) when those change.
WORLD_SITUATIONS = ['LR_roman_world', 'LR_hellenistic_world']
GEO_PRESETS = []   # extra fixed presets: ('geo:a+b', 'name')
_geo, _geo_sig = None, None


def geo_presets():
    m = model()
    out = list(GEO_PRESETS)
    for sit in WORLD_SITUATIONS:
        p = os.path.join(MOD, 'common', 'situation', 'situations', sit + '.txt')
        if not os.path.exists(p):
            continue
        try:
            nodes = pdx.parse(pdx.read(p))
        except Exception:
            continue
        top = next((n for n in nodes if n.key == sit and n.is_block), None)
        sr = next((n for n in (top.value if top else []) if n.key == 'sub_regions' and n.is_block), None)
        subs = []
        for s in (sr.value if sr else []):
            if s.key and s.is_block:
                g = next((x for x in s.value if x.key == 'geographical_regions' and x.is_block), None)
                names = [x.value for x in (g.value if g else []) if x.key is None and not x.is_block]
                if names:
                    subs.append((s.key, names))
        if not subs:
            continue
        world = m.name(sit) or sit
        out.append(('geo:' + '+'.join(n for _k, ns in subs for n in ns), world))
        for k, ns in subs:
            out.append(('geo:' + '+'.join(ns), f'{world}: {m.name(f"{sit}_sub_region_{k}") or k}'))
    return out


def geo_regions():
    """name -> {counties, duchies, kingdoms, empires, provinces, regions} from map_data/geographical_regions."""
    global _geo, _geo_sig
    files = sorted(M._walk(MOD, 'map_data/geographical_regions'))
    sig = tuple((p, os.path.getmtime(p)) for p in files)
    with _lock:
        if _geo is not None and sig == _geo_sig:
            return _geo
        out = {}
        for p in files:
            try:
                nodes = pdx.parse(pdx.read(p))
            except Exception:
                continue
            for n in nodes:
                if not (n.key and n.is_block):
                    continue
                d = {}
                for f in n.value:
                    if f.key in ('counties', 'duchies', 'kingdoms', 'empires', 'provinces', 'regions') and f.is_block:
                        d.setdefault(f.key, []).extend(x.value for x in f.value if x.key is None and not x.is_block)
                d['_file'] = os.path.basename(p)
                out[n.key] = d
        _geo, _geo_sig = out, sig
        return out


_under, _under_model = None, None


def landed_counties_under():
    """title -> counties nested under it in landed_titles (cached per model)."""
    global _under, _under_model
    m = model()
    with _lock:
        if _under_model is m:
            return _under
        out = defaultdict(set)
        for k, t in m.titles.items():
            if t.tier == 'c':
                cur, seen = t.parent, set()
                while cur and cur not in seen:
                    seen.add(cur)
                    out[cur].add(k)
                    cur = m.titles[cur].parent if cur in m.titles else None
        _under, _under_model = out, m
        return out


_geolist, _geolist_key = None, None


def geo_list():
    """Every geographical region with its county count and source file, for the region dropdown."""
    global _geolist, _geolist_key
    regs = geo_regions()
    key = (id(regs), id(model()))
    if _geolist is not None and _geolist_key == key:
        return _geolist
    out = []
    for name, d in regs.items():
        try:
            n = len(geo_counties(name))
        except (ValueError, RecursionError):
            n = 0
        if n:
            out.append({'id': 'geo:' + name, 'name': name, 'file': d.get('_file', ''), 'n': n})
    out.sort(key=lambda x: (x['file'], x['name']))
    _geolist, _geolist_key = out, key
    return out


def geo_counties(spec):
    """Counties of one or more geographical regions ("a+b"). Duchies, kingdoms and empires count by the
    landed_titles nesting, as the game reads geographical regions."""
    m = model()
    regs = geo_regions()
    under = landed_counties_under()
    out, seen = set(), set()

    def walk(name):
        if name in seen:
            return
        seen.add(name)
        if name not in regs:
            raise ValueError(f'no geographical region {name}')
        d = regs[name]
        out.update(c for c in d.get('counties', []) if c in m.titles)
        for h in d.get('duchies', []) + d.get('kingdoms', []) + d.get('empires', []):
            out.update(under.get(h, ()))
        for pid in d.get('provinces', []):
            c = m.province_county.get(int(pid)) if str(pid).isdigit() else None
            if c:
                out.add(c)
        for r in d.get('regions', []):
            walk(r)

    for name in spec.split('+'):
        walk(name.strip())
    return out


def region_focus(rid):
    m = model()
    if rid == 'frankish':
        return frankish_counties(), 'The Frankish world'
    if rid.startswith('geo:'):
        name = next((n for r, n in geo_presets() if r == rid), rid[4:].replace('+', ' + '))
        return geo_counties(rid[4:]), name
    if rid == 'world':
        return {k for k, t in m.titles.items() if t.tier == 'c'}, 'Whole map'
    if rid.startswith('title:'):
        k = rid[6:]
        if k not in m.titles:
            raise ValueError(f'unknown title {k}')
        if m.titles[k].tier == 'c':
            return {k}, m.name(k) or k
        return counties_under(k, REGION_DATE), m.name(k) or k
    raise ValueError(f'unknown region {rid}')


_region_lock = threading.Lock()


def region_build(rid):
    """One build at a time: the page asks for a region's data and image together, and two parallel rebuilds
    would delete each other's cache files."""
    with _region_lock:
        return _region_build(rid)


def _region_build(rid):
    """Writes cache/region_<id>.png (county index image, R*256+G; 0 sea, 1 land without county, 2 wasteland)
    and returns its metadata. Cached against the map files and landed titles."""
    import numpy as np
    from PIL import Image
    m = model()
    safe = re.sub(r"[^\w\-]+", '_', rid)
    focus, name = region_focus(rid)
    sig = hashlib.md5((rid + ','.join(sorted(focus)) + str(os.path.getmtime(os.path.join(MOD, 'map_data', 'provinces.png'))) +
                       str(sorted((t.file, t.line) for t in m.titles.values() if t.tier == 'c')[:50]) +
                       str(len(m.titles)) +
                       # barony moves change which county a province belongs to without moving any county line
                       str(sorted(m.province_county.items()))).encode()).hexdigest()[:10]
    meta_p = os.path.join(CACHE, f'region_{safe}_{sig}.json')
    png_p = os.path.join(CACHE, f'region_{safe}_{sig}.png')
    if os.path.exists(meta_p) and os.path.exists(png_p):
        return json.load(open(meta_p, encoding='utf-8')), png_p
    if not focus:
        raise ValueError('region has no counties')
    pids = raster()
    H0, W0 = pids.shape
    maxpid = int(pids.max()) + 1
    county_of = np.zeros(maxpid, dtype=np.int32)
    ckeys = sorted({c for c in m.province_county.values()})
    cnum = {c: i + 1 for i, c in enumerate(ckeys)}
    for pid, c in m.province_county.items():
        if pid < maxpid:
            county_of[pid] = cnum[c]
    focus_nums = np.array(sorted(cnum[c] for c in focus if c in cnum), dtype=np.int32)
    is_focus = np.zeros(len(ckeys) + 1, dtype=bool)
    is_focus[focus_nums] = True
    step = 4
    small = county_of[pids[::step, ::step]]
    ys, xs = np.nonzero(is_focus[small])
    if len(ys) == 0:
        raise ValueError('region not on the map')
    y0, y1, x0, x1 = ys.min() * step, (ys.max() + 1) * step, xs.min() * step, (xs.max() + 1) * step
    pad = max(60, int(0.06 * max(y1 - y0, x1 - x0)))
    y0, y1, x0, x1 = max(0, y0 - pad), min(H0, y1 + pad), max(0, x0 - pad), min(W0, x1 + pad)
    scale = max(1, math.ceil(max(y1 - y0, x1 - x0) / MAX_SIDE))
    crop = pids[y0:y1:scale, x0:x1:scale].astype(np.int32)
    sea, waste = sea_waste()
    cn = county_of[crop]
    present = np.unique(cn)
    present = present[present > 0]
    order = sorted(present.tolist(), key=lambda n: (not is_focus[n], ckeys[n - 1]))
    remap = np.zeros(len(ckeys) + 1, dtype=np.int32)
    first = 3
    counties = []
    for i, n in enumerate(order):
        remap[n] = first + i
        k = ckeys[n - 1]
        counties.append({'key': k, 'name': m.name(k) or k, 'focus': bool(is_focus[n])})
    idx = remap[cn]
    seamask = np.isin(crop, np.array(sorted(sea | {0}), dtype=np.int32))
    wastemask = np.isin(crop, np.array(sorted(waste), dtype=np.int32))
    idx = np.where(idx > 0, idx, np.where(seamask, 0, np.where(wastemask, 2, 1)))
    img = np.zeros(idx.shape + (3,), dtype=np.uint8)
    img[..., 0] = idx >> 8
    img[..., 1] = idx & 255
    os.makedirs(CACHE, exist_ok=True)
    for old in os.listdir(CACHE):
        if old.startswith(f'region_{safe}_'):
            os.remove(os.path.join(CACHE, old))
    Image.fromarray(img).save(png_p, optimize=True)
    meta = {'id': rid, 'name': name, 'width': int(idx.shape[1]), 'height': int(idx.shape[0]), 'first': first,
            'scale': scale, 'origin': [int(x0), int(y0)], 'counties': counties,
            'focus_count': int(sum(1 for c in counties if c['focus']))}
    json.dump(meta, open(meta_p, 'w', encoding='utf-8'), ensure_ascii=False, separators=(',', ':'))
    return meta, png_p


@pinned
def region_state(rid, date, whatif=None):
    """Per-county arrays for the region at a date, plus the titles and characters they refer to.
    whatif: layout ids (effect_layouts()) applied on top of the history; then d/k/e/h follow them, `wi` marks each
    county 0 unchanged / 1 changed / 2 in a conflict, and `whatif` sums it up (2026-11-24)."""
    meta, _ = region_build(rid)
    m, ch = model(), chars()
    st = State(date)
    keys = [c['key'] for c in meta['counties']]
    out = {'date': dstr(date), 'holder': [], 'status': [], 'chain': [], 'd': [], 'k': [], 'e': [], 'h': []}
    over, conflicts, unknown = whatif_overrides(whatif) if whatif else ({}, {}, [])
    if whatif:
        out['wi'] = []
    titles, people = set(), set()
    for k in keys:
        h = st.holder.get(k)
        chain = st.realm_chain(k)
        out['holder'].append(h)
        out['status'].append(ch.status(h, date) if h else 'none')
        out['chain'].append(chain)
        titles.update(chain)
        if h:
            people.add(h)
        base = [lg2 for lg2, _s in m.chain_at(k, date)]
        if whatif:
            wchain = chain_whatif(m, k, date, over)
            chain = {x[0]: x for x in wchain}
            bchain = {x[0]: x for x in base}
            flag = 2 if any(x in conflicts for x in [k] + wchain) else (1 if any(chain.get(t) != bchain.get(t) for t in 'dkeh') else 0)
            out['wi'].append(flag)
        else:
            chain = {x[0]: x for x in base}
        for t in 'dkeh':
            v = chain.get(t)
            out[t].append(v)
            if v:
                titles.add(v)
    for t in list(titles):
        hh = st.holder.get(t)
        if hh:
            people.add(hh)
    if whatif:
        lays = effect_layouts()
        in_region = set(keys)
        out['whatif'] = {
            'layouts': [{'id': i, 'name': lays[i]['name'], 'file': lays[i]['file'], 'line': lays[i]['line'],
                         'edges': len(lays[i]['edges'])} for i in whatif if i in lays],
            'unknown': unknown, 'changed': sum(1 for x in out['wi'] if x == 1), 'conflicted': sum(1 for x in out['wi'] if x == 2),
            'conflicts': [{'title': c, 'name': m.name(c) or c, 'parents': [{'title': p, 'name': m.name(p) or p, 'layout': lid}
                                                                         for p, lid in v]}
                          for c, v in sorted(conflicts.items()) if c in in_region or c[0] != 'c'][:200]}
        titles |= {p for v in conflicts.values() for p, _l in v}
    out['titles'] = {t: title_brief(t, st) for t in titles}
    out['people'] = {p: {'name': ch.label(p) or p, 'status': ch.status(p, date)} for p in people}
    # 2026-12-05: province history of each county's capital province (Culture / Faith / Holding map modes)
    import provinces_edit as PE
    pc = {'culture': {}, 'rite': {}, 'holding': {}}
    for fk, ok in (('culture', 'culture'), ('rite', 'faith'), ('holding', 'holding')):
        out[ok] = []
    for k in keys:
        ps = PE.county_state(k, date)
        for fk, ok in (('culture', 'culture'), ('rite', 'faith'), ('holding', 'holding')):
            v = ps.get(fk)
            out[ok].append(v)
            if v and v not in pc[fk]:
                pc[fk][v] = PE.colour_of(fk, v)
    out['pcol'] = {'culture': pc['culture'], 'faith': pc['rite'], 'holding': pc['holding']}
    # 2026-12-08: Name list map mode: each county's culture -> its culture's (first) name list
    try:
        import namelists as NL
        cl = NL.culture_list_map()
    except Exception:  # noqa
        cl = {}
    out['namelist'] = [cl.get(v) if v else None for v in out['culture']]
    out['pcol']['namelist'] = {}
    return out


def title_brief(t, st=None):
    m = model()
    tt = m.titles.get(t)
    col = tt.color if tt and tt.color else None
    if not col:
        h = hashlib.md5(t.encode()).digest()
        col = (60 + h[0] % 170, 60 + h[1] % 170, 60 + h[2] % 170)
    d = {'name': m.name(t) or t, 'color': list(col), 'tier': t[0]}
    if st is not None:
        d['holder'] = st.holder.get(t)
    return d


# ---------------------------------------------------------------- title detail
@pinned
def title_detail(key, date):
    m, ch = model(), chars()
    if key not in m.titles and key not in m.hist_blocks:
        raise ValueError(f'unknown title {key}')
    st = State(date)
    entries = []
    for d, f, line, fields in sorted(m.hist_dates.get(key, []), key=lambda x: (x[0], x[1], x[2])):
        fl = {}
        for k, vs in fields.items():
            fl[k] = vs
        hs = {v: ch.status(v, d) for v in fl.get('holder', []) if v != '0'}
        entries.append({'date': dstr(d), 'file': f, 'line': line, 'fields': fl, 'holder_status': hs})
    people = set()
    for e in entries:
        for v in e['fields'].get('holder', []):
            if v != '0':
                people.add(v)
    h = st.holder.get(key)
    if h:
        people.add(h)
    t = m.titles.get(key)
    dj = [{'key': lg, 'name': m.name(lg) or lg, 'src': src if src == 'landed' else f'{src[0]}:{src[1]}'}
          for lg, src in m.chain_at(key, date)]
    ruler = st.ruler_title(key)
    lg = st.liege_title(ruler or key)
    defacto = []
    cur = key
    seen = {key}
    while True:
        cur_r = st.ruler_title(cur) or cur
        nxt = st.liege_title(cur_r)
        if not nxt or nxt in seen:
            break
        seen.add(nxt)
        defacto.append({'key': nxt, 'name': m.name(nxt) or nxt, 'holder': st.holder.get(nxt)})
        if st.holder.get(nxt):
            people.add(st.holder[nxt])
        cur = st.ruler_title(nxt) or nxt
        if len(defacto) > 10:
            break
    vassals = []
    if t and t.tier != 'b':
        for k2, t2 in m.titles.items():
            if t2.tier != 'b' and m.dejure_at(k2, date)[0] == key:
                vassals.append(k2)
    held = st.held.get(h, []) if h else []
    out = {
        'key': key, 'name': m.name(key) or key, 'tier': key[0],
        'landed': (t.file + ':' + str(t.line)) if t else None, 'landed_parent': t.parent if t else None,
        'blocks': [f'{f}:{l}' for f, l in m.hist_blocks.get(key, [])],
        'entries': entries, 'holder': h, 'ruler': ruler, 'liege': lg, 'dejure_chain': dj, 'defacto_chain': defacto,
        'dejure_vassals': [{'key': v, 'name': m.name(v) or v} for v in sorted(vassals, key=lambda v: (-TIER_ORDER.get(v[0], 0), v))],
        'held_by_holder': [{'key': x, 'name': m.name(x) or x} for x in sorted(held, key=lambda v: (-TIER_ORDER.get(v[0], 0), v))],
        'people': {p: ch.brief(p, date) for p in people},
        'color': title_brief(key)['color'],
        'sets': sorted(m.title_set.get(key, [])),
        'tenures': title_tenures(key),
        'script': script_layout(key),
    }
    if key[0] == 'c':
        cul, fai = county_culture_faith(key, date)
        out['culture'], out['faith'] = cul, fai
    return out


def script_layout(key):
    """De jure moves made by static effects (set_de_jure_liege_title), for titles whose layout is script-driven
    (the Frankish/German regna and missatica have no history at all)."""
    m = model()
    eff = effect_dejure_edges()
    up = [{'key': p, 'name': m.name(p) or p, 'where': f'{f}:{l}'} for p, f, l in eff.get(key, [])]
    down = defaultdict(list)
    for c, lst in eff.items():
        for p, f, l in lst:
            if p == key:
                down[f].append((c, l))
    under = []
    for f, cl in sorted(down.items()):
        cs = sorted({c for c, _l in cl})
        under.append({'file': f, 'n': len(cs), 'line': min(l for _c, l in cl),
                      'titles': [{'key': c, 'name': m.name(c) or c} for c in cs[:60]]})
    return {'moves_to': up, 'receives': under}


def search_titles(q, limit=30):
    m = model()
    q = q.strip().lower()
    if not q:
        return []
    res = []
    for k, t in m.titles.items():
        if t.tier == 'b':
            continue
        nm = (m.name(k) or '')
        score = 0 if k.lower() == q else 1 if k.lower().startswith(q) else 2 if q in k.lower() else 3 if q in nm.lower() else None
        if score is not None:
            res.append((score, TIER_ORDER.get(k[0], 0) * -1, k, nm))
    res.sort()
    return [{'key': k, 'name': nm} for _s, _t, k, nm in res[:limit]]


def search_chars(q, date=None, limit=30):
    ch = chars()
    q = q.strip().lower()
    if not q:
        return []
    res = []
    for cid, c in ch.c.items():
        if cid.lower() == q:
            res.append((0, cid))
        elif cid.lower().startswith(q):
            res.append((1, cid))
        else:
            lab = (ch.label(cid) or '').lower() if q.isalpha() or ' ' in q else ''
            if q in lab:
                res.append((2, cid))
        if len(res) > 400:
            break
    res.sort(key=lambda x: (x[0], ch.status(x[1], date) != '' if date else False, x[1]))
    return [ch.brief(cid, date) for _s, cid in res[:limit]]


# ---------------------------------------------------------------- span parser for exact edits
_TOK = re.compile(r'#[^\n]*|"(?:[^"\\\n]|\\.)*"|[<>!?]=|[=<>{}]|[^\s{}=<>!?#"]+')
_OPS = {'=', '<', '>', '<=', '>=', '!=', '?='}


class S:
    __slots__ = ('key', 'kpos', 'val', 'vstart', 'vend')

    def __init__(self, key, kpos, val, vstart, vend):
        self.key, self.kpos, self.val, self.vstart, self.vend = key, kpos, val, vstart, vend

    @property
    def block(self):
        return isinstance(self.val, list)


def parse_spans(text):
    toks = [(m.group(0), m.start(), m.end()) for m in _TOK.finditer(text) if m.group(0)[0] != '#']
    n = len(toks)
    pos = 0

    def block():
        nonlocal pos
        items = []
        while pos < n:
            t, s, e = toks[pos]
            if t == '}':
                pos += 1
                return items, e
            if t == '{':
                pos += 1
                sub, end = block()
                items.append(S(None, s, sub, s, end))
                continue
            if pos + 1 < n and toks[pos + 1][0] in _OPS:
                pos += 2
                if pos < n and toks[pos][0] == '{':
                    vs = toks[pos][1]
                    pos += 1
                    sub, end = block()
                    items.append(S(t, s, sub, vs, end))
                elif pos < n:
                    vt, vs, ve = toks[pos]
                    pos += 1
                    if pos < n and toks[pos][0] == '{' and vt in ('rgb', 'hsv', 'hsv360', 'list'):
                        pos += 1
                        sub, end = block()
                        items.append(S(t, s, sub, vs, end))
                    else:
                        items.append(S(t, s, vt, vs, ve))
                continue
            items.append(S(None, s, t, s, e))
            pos += 1
        return items, len(text)

    items, _ = block()
    return items


def _ls(text, pos):
    return text.rfind('\n', 0, pos) + 1


def _le(text, pos):
    i = text.find('\n', pos)
    return len(text) if i < 0 else i


def find_blocks(text, key):
    return [n for n in parse_spans(text) if n.key == key and n.block]


def _entries(blk):
    return [c for c in blk.val if c.key and DATE_RE.match(c.key) and c.block]


def _entry_indent(text, blk):
    es = _entries(blk)
    if es:
        ls = _ls(text, es[0].kpos)
        ind = text[ls:es[0].kpos]
        if not ind.strip():
            return ind
    return '\t'


def op_set(text, key, date, field, value):
    """Set `field = value` at `date` inside the title's block. Returns (new_text, note)."""
    blks = find_blocks(text, key)
    if len(blks) != 1:
        raise ValueError(f'{key}: {len(blks)} blocks in this file')
    blk = blks[0]
    same = [e for e in _entries(blk) if pdx.as_date(e.key) == date]
    for e in reversed(same):
        for f in e.val:
            if f.key == field and not f.block:
                if f.val == value:
                    return text, f'{key} {dstr(date)}: {field} is already {value}'
                return text[:f.vstart] + value + text[f.vend:], f'{key} {dstr(date)}: {field} {f.val} → {value}'
    ind = _entry_indent(text, blk)
    if same:
        e = same[-1]
        eind = text[_ls(text, e.kpos):e.kpos]
        if eind.strip():
            eind = ind
        close = e.vend - 1
        if '\n' not in text[e.vstart:close]:
            inner = text[e.vstart + 1:close].strip()
            body = (f'{eind}\t{inner}\n' if inner else '') + f'{eind}\t{field} = {value}\n'
            new = '{\n' + body + eind + '}'
            return text[:e.vstart] + new + text[e.vend:], f'{key} {dstr(date)}: added {field} = {value} to the entry'
        cls = _ls(text, close)
        if not text[cls:close].strip():
            return text[:cls] + f'{eind}\t{field} = {value}\n' + text[cls:], f'{key} {dstr(date)}: added {field} = {value} to the entry'
        return (text[:close] + f'\n{eind}\t{field} = {value}\n{eind}' + text[close:],
                f'{key} {dstr(date)}: added {field} = {value} to the entry')
    line = f'{ind}{dstr(date)} = {{ {field} = {value} }}\n'
    later = [e for e in _entries(blk) if pdx.as_date(e.key) > date]
    if later:
        pos = _ls(text, later[0].kpos)
        if text[pos:later[0].kpos].strip():
            # entry shares its line with something else; insert on its own line before it
            return text[:later[0].kpos] + line.lstrip() + ind + text[later[0].kpos:], f'{key}: new entry {dstr(date)}'
        while pos > 0:
            prev = _ls(text, pos - 1)
            if text[prev:pos].strip().startswith('#'):
                pos = prev
            else:
                break
        return text[:pos] + line + text[pos:], f'{key}: new entry {dstr(date)} {field} = {value}'
    close = blk.vend - 1
    cls = _ls(text, close)
    if not text[cls:close].strip():
        return text[:cls] + line + text[cls:], f'{key}: new entry {dstr(date)} {field} = {value}'
    return text[:close] + '\n' + line + text[close:], f'{key}: new entry {dstr(date)} {field} = {value}'


def op_remove(text, key, date, field, value=None):
    blks = find_blocks(text, key)
    if len(blks) != 1:
        raise ValueError(f'{key}: {len(blks)} blocks in this file')
    for e in reversed([e for e in _entries(blks[0]) if pdx.as_date(e.key) == date]):
        hits = [f for f in e.val if f.key == field and not f.block and (value is None or f.val == value)]
        if not hits:
            continue
        f = hits[-1]
        if len(e.val) == 1:
            ls, le = _ls(text, e.kpos), _le(text, e.vend)
            after = text[e.vend:le].strip()
            if not text[ls:e.kpos].strip() and (not after or after.startswith('#')):
                return text[:ls] + text[min(len(text), le + 1):], f'{key}: removed entry {dstr(date)} ({field} = {f.val})'
            return text[:e.kpos] + text[e.vend:], f'{key}: removed entry {dstr(date)}'
        ls, le = _ls(text, f.kpos), _le(text, f.vend)
        after = text[f.vend:le].strip()
        if not text[ls:f.kpos].strip() and (not after or after.startswith('#')):
            return text[:ls] + text[min(len(text), le + 1):], f'{key} {dstr(date)}: removed {field} = {f.val}'
        s, e2 = f.kpos, f.vend
        if e2 < len(text) and text[e2] == ' ':
            e2 += 1
        return text[:s] + text[e2:], f'{key} {dstr(date)}: removed {field} = {f.val}'
    raise ValueError(f'{key}: no {field} entry at {dstr(date)}')


def op_new_block(text, key, date, field, value):
    if not text.endswith('\n'):
        text += '\n'
    return text + f'\n{key} = {{\n\t{dstr(date)} = {{ {field} = {value} }}\n}}\n', f'{key}: new block with {dstr(date)} {field} = {value}'


# ---------------------------------------------------------------- files
def fpath(rel):
    """'@tools/x' is the project's tools folder (generator data); anything else is relative to the mod."""
    if rel.startswith('@tools/'):
        return os.path.join(ROOT, 'tools', rel[7:])
    if rel.startswith('@editor/'):
        return os.path.join(HERE, rel[8:])
    if rel.startswith('@root/'):
        return os.path.join(ROOT, rel[6:])
    return os.path.join(MOD, rel)


def read_file(rel):
    p = fpath(rel)
    if not os.path.exists(p):
        return None
    raw = open(p, 'rb').read()
    bom = raw.startswith(b'\xef\xbb\xbf')
    t = raw.decode('utf-8-sig')
    crlf = '\r\n' in t
    return {'rel': rel, 'raw': raw, 'bom': bom, 'crlf': crlf, 'text': t.replace('\r\n', '\n'),
            'hash': hashlib.sha1(raw).hexdigest()}


def encode(f, text):
    if f['crlf']:
        text = text.replace('\n', '\r\n')
    return (b'\xef\xbb\xbf' if f['bom'] else b'') + text.encode('utf-8')


def choose_file(key, field, value, date):
    """File for a title that has no history block yet."""
    m = model()
    st = State(date)
    votes = Counter()
    if key[0] == 'c':
        duchy = m.dejure_at(key, date)[0] or (m.titles[key].parent if key in m.titles else None)
        for k2, t2 in m.titles.items():
            if t2.tier == 'c' and k2 != key and m.dejure_at(k2, date)[0] == duchy:
                for f, _l in m.hist_blocks.get(k2, []):
                    if f.startswith('history/titles/Age 1'):
                        votes[f] += 1
        if not votes:
            for f, _l in m.hist_blocks.get(m.titles[key].parent, []) if key in m.titles else []:
                votes[f] += 1
        return votes.most_common(1)[0][0] if votes else 'history/titles/Age 1 De Jure Base List/LR_county_titles.txt'
    ruler = value if field == 'holder' and value != '0' else st.holder.get(key)
    if ruler:
        for t in st.held.get(ruler, []):
            if t[0] != 'c':
                for f, _l in m.hist_blocks.get(t, []):
                    votes[f] += 3
        for t in st.held.get(ruler, []):
            for f, _l in m.hist_blocks.get(t, []):
                votes[f] += 1
    if not votes and field in ('liege', 'de_jure_liege') and value != '0':
        # 2026-11-24: the liege being set counts too (a new province whose first entry is de_jure_liege = its diocese)
        for f, _l in m.hist_blocks.get(value, []):
            votes[f] += 1
    if not votes:
        lg = m.dejure_at(key, date)[0]
        for f, _l in m.hist_blocks.get(lg, []) if lg else []:
            votes[f] += 1
    if not votes:
        # 2026-11-24: titles of the same family (same key prefix): a new d_roman_province_x goes where the other
        # d_roman_province_* blocks are. Tries the longest prefix first (d_roman_province_, then d_roman_).
        parts = key.split('_')
        for n in range(len(parts) - 1, 1, -1):
            pre = '_'.join(parts[:n]) + '_'
            for k2, blocks in m.hist_blocks.items():
                if k2 != key and k2.startswith(pre):
                    for f, _l in blocks:
                        votes[f] += 1
            if votes:
                break
    return votes.most_common(1)[0][0] if votes else None


# ---------------------------------------------------------------- filler characters
EDU = ['diplomacy', 'martial', 'stewardship', 'intrigue', 'learning']
PERSONALITY = [('brave', 'craven'), ('calm', 'wrathful'), ('chaste', 'lustful'), ('content', 'ambitious'),
               ('diligent', 'lazy'), ('generous', 'greedy'), ('gregarious', 'shy'), ('honest', 'deceitful'),
               ('humble', 'arrogant'), ('just', 'arbitrary'), ('patient', 'impatient'), ('temperate', 'gluttonous'),
               ('trusting', 'paranoid'), ('zealous', 'cynical'), ('forgiving', 'vengeful'), ('stubborn', 'fickle')]
_namelists = {}


def culture_name_list(culture):
    if not _namelists:
        for p in M._walk(MOD, 'common/culture/cultures'):
            try:
                nodes = pdx.parse(pdx.read(p))
            except Exception:
                continue
            for n in nodes:
                if n.key and n.is_block:
                    nl = next((x.value for x in n.value if x.key == 'name_list' and not x.is_block), None)
                    if nl:
                        _namelists.setdefault('c:' + n.key, nl)
        # vanilla first, so the mod's own lists win; the mod doesn't replace_path name_lists
        for p in list(M._walk(M.GAME, 'common/culture/name_lists')) + list(M._walk(MOD, 'common/culture/name_lists')):
            try:
                nodes = pdx.parse(pdx.read(p))
            except Exception:
                continue
            for n in nodes:
                if n.key and n.is_block:
                    d = {}
                    for x in n.value:
                        if x.key in ('male_names', 'female_names') and x.is_block:
                            names = []

                            def walk(ns):
                                for y in ns:
                                    if y.is_block:
                                        walk(y.value)
                                    elif y.key is None and y.value:
                                        names.append(y.value)
                            walk(x.value)
                            d[x.key] = names
                    _namelists['n:' + n.key] = d
    nl = _namelists.get('c:' + (culture or ''))
    return _namelists.get('n:' + nl, {}) if nl else {}


def filler_proposal(county, date, culture=None, faith=None, female=False, name=None, seed=None):
    m, ch = model(), chars()
    st = State(date)
    if not culture or not faith:
        cul, fai = county_culture_faith(county, date)
        prev = None
        tl = timeline().h.get(county)
        if tl:
            i = bisect_right(tl[0], date)
            for v in reversed(tl[1][:i]):
                if v != '0' and v in ch.c:
                    prev = ch.c[v]
                    break
        culture = culture or cul or (prev and prev['culture'])
        faith = faith or fai or (prev and prev['faith'])
    base = 'LR_filler_' + re.sub(r'^[a-z]_', '', county) + f'_{date[0]}'
    cid, i = base, 2
    while cid in ch.c:
        cid, i = f'{base}_{i}', i + 1
    rnd = random.Random(seed if seed is not None else cid)
    names = culture_name_list(culture).get('female_names' if female else 'male_names') or []
    name = name or (rnd.choice(names) if names else ('Filla' if female else 'Filler'))
    age = rnd.randint(22, 42)
    birth = (date[0] - age, rnd.randint(1, 12), rnd.randint(1, 28))
    death_y = max(birth[0] + rnd.randint(52, 72), date[0] + 3)
    death = (death_y, rnd.randint(1, 12), rnd.randint(1, 28))
    pairs = rnd.sample(PERSONALITY, 3)
    traits = [f'education_{rnd.choice(EDU)}_{rnd.randint(1, 4)}'] + [rnd.choice(p) for p in pairs]
    return {'id': cid, 'name': name, 'culture': culture, 'faith': faith, 'female': female,
            'birth': dstr(birth), 'death': dstr(death), 'traits': traits, 'county': county, 'date': dstr(date)}


def filler_text(p, nl):
    lines = [f"{p['id']} = {{ # filler lord for {p['county']} from {p['date']} (title history editor)",
             f"\tname = {p['name']}"]
    if p.get('female'):
        lines.append('\tfemale = yes')
    if p.get('faith'):
        lines.append(f"\trite = {p['faith']}")
    if p.get('culture'):
        lines.append(f"\tculture = {p['culture']}")
    for t in p['traits']:
        lines.append(f'\ttrait = {t}')
    lines += [f"\t{p['birth']} = {{", '\t\tbirth = yes', '\t}']
    if p.get('death'):
        lines += [f"\t{p['death']} = {{", '\t\tdeath = yes', '\t}']
    lines.append('}')
    return nl.join(lines) + nl


# ---------------------------------------------------------------- plans
def plan(ops, file_overrides=None):
    """Checks the files once (model()), then plans with that model pinned (see _pinned)."""
    global _pinned
    model()
    with _lock:
        _pinned += 1
    try:
        return _plan(ops, file_overrides)
    finally:
        with _lock:
            _pinned -= 1


def _plan(ops, file_overrides=None):
    """ops: [{op: set|remove|filler, title, date, field, value, filler: {...}}].
    Returns {files: {rel: {...}}, notes, errors, warnings} with the new text of every touched file."""
    m, ch = model(), chars()
    file_overrides = file_overrides or {}
    files, notes, errors, warnings = {}, [], [], []
    new_chars = {}
    new_dyns = {}
    states = {}

    def get(rel):
        if rel not in files:
            f = read_file(rel)
            if f is None:
                outside = rel.startswith('@')
                f = {'rel': rel, 'raw': b'', 'bom': not outside, 'crlf': not outside, 'text': '', 'hash': None, 'new': True}
            f['new_text'] = f['text']
            files[rel] = f
        return files[rel]

    expanded = []
    for op in ops:
        if op.get('op') in ('set_add', 'create_title', 'registry_save', 'set_create'):
            try:
                sub, n_, w_ = {'set_add': expand_set_add, 'create_title': expand_create,
                               'registry_save': expand_registry_save, 'set_create': expand_set_create}[op['op']](op)
                expanded += sub
                notes += n_
                warnings += w_
            except (ValueError, KeyError) as e:
                errors.append(str(e))
        else:
            expanded.append(op)
    if any(op.get('op') in TYPES_GEN_OPS for op in ops):
        expanded.append({'op': 'gen_run', 'date': '6066.1.1', 'run': TYPES_GEN})
    ops = expanded
    gen_runs = []
    created = {o['title'] for o in ops if o.get('new_title')}

    for op in ops:
        kind = op.get('op')
        try:
            if kind in ('char_edit', 'char_create', 'dyn_create'):   # character editor (chars_edit.py)
                import chars_edit
                chars_edit.plan_op(op, get, notes, warnings, errors, new_chars, new_dyns)
                continue
            if kind in ('prov_set', 'prov_remove'):   # province history (provinces_edit.py, 2026-12-05)
                import provinces_edit
                provinces_edit.plan_op(op, get, notes, warnings, errors)
                continue
            date = pdate(op['date'])
            if kind == 'effect_insert':
                f = get(op['file'])
                like, to = op['like'], op['county']
                # the placement block in the original text: title:<like> = { ... set_de_jure_liege_title ... } on op line
                orig = f['text']
                line_starts = [0] + [i + 1 for i, ch in enumerate(orig) if ch == '\n']
                at = line_starts[op['line'] - 1] if op['line'] - 1 < len(line_starts) else len(orig)

                def find_block(nodes):
                    for nd in nodes:
                        if nd.block:
                            if nd.key == f'title:{like}' and nd.kpos <= at + 200 and nd.vend >= at and any(
                                    c.key == 'set_de_jure_liege_title' for c in nd.val):
                                return nd
                            r = find_block(nd.val)
                            if r:
                                return r
                    return None
                blk = find_block(parse_spans(orig))
                if not blk:
                    raise ValueError(f"{op['file']}:{op['line']} no longer places {like}; preview again")
                ls = _ls(orig, blk.kpos)
                le = _le(orig, blk.vend)
                block_text = orig[ls:blk.vend]
                tail = orig[blk.vend:le]
                # the same block, counted among identical blocks, in the current (maybe already edited) text
                k = orig[:ls].count(block_text)
                cur = f['new_text']
                pos = -1
                for _ in range(k + 1):
                    pos = cur.find(block_text, pos + 1)
                if pos < 0:
                    raise ValueError(f"{op['file']}: the {like} block moved; preview again")
                end = _le(cur, pos + len(block_text))
                new_block = block_text.replace(f'title:{like} ', f'title:{to} ', 1).replace(f'title:{like}=', f'title:{to}=', 1)
                new_block += f" # LR {time.strftime('%Y-%m-%d')}: like {like} (title history editor)"
                f['new_text'] = cur[:end] + '\n' + new_block + cur[end:]
                first = ' '.join(block_text.split())[:90]
                notes.append(f"{op['file']}: {to} placed like {like} ({first})")
                continue
            if kind == 'write_whole':
                f = get(op['file'])
                f['new_text'] = op['text']
                if op.get('note'):
                    notes.append(op['note'])
                continue
            if kind == 'gen_run':
                if op['run'] not in gen_runs:
                    gen_runs.append(op['run'])
                continue
            if kind in ('insert_after', 'replace_in'):
                f = get(op['file'])
                cur = f['new_text']
                pos = -1
                for _ in range(op['k'] + 1):
                    pos = cur.find(op['anchor'], pos + 1)
                    if pos < 0:
                        break
                if pos < 0:
                    raise ValueError(f"{op['file']}: the text to edit was not found; preview again")
                if kind == 'insert_after':
                    end = _le(cur, pos + len(op['anchor']))
                    f['new_text'] = cur[:end] + op['text'] + cur[end:]
                else:
                    seg = cur[pos:pos + len(op['anchor'])]
                    if op['old'] not in seg:
                        raise ValueError(f"{op['file']}: {op['old']} not in the line to edit")
                    f['new_text'] = cur[:pos] + seg.replace(op['old'], op['new'], 1) + cur[pos + len(op['anchor']):]
                if op.get('note'):
                    notes.append(op['note'])
                continue
            if kind == 'effect_place':
                f = get(op['file'])
                anchor, to, parent = op['anchor'], op['title'], op['parent']
                orig = f['text']
                line_starts = [0] + [i + 1 for i, ch in enumerate(orig) if ch == '\n']
                at = line_starts[op['line'] - 1] if op['line'] - 1 < len(line_starts) else len(orig)

                def find_anchor(nodes):
                    for nd in nodes:
                        if nd.block:
                            if nd.key == f'title:{anchor}' and nd.kpos <= at + 200 and nd.vend >= at and any(
                                    c.key == 'set_de_jure_liege_title' for c in nd.val):
                                return nd
                            r = find_anchor(nd.val)
                            if r:
                                return r
                    return None
                blk = find_anchor(parse_spans(orig))
                if not blk:
                    raise ValueError(f"{op['file']}:{op['line']} no longer places {anchor}; preview again")
                ls = _ls(orig, blk.kpos)
                block_text = orig[ls:blk.vend]
                indent = orig[ls:blk.kpos]
                k = orig[:ls].count(block_text)
                cur = f['new_text']
                pos = -1
                for _ in range(k + 1):
                    pos = cur.find(block_text, pos + 1)
                if pos < 0:
                    raise ValueError(f"{op['file']}: the {anchor} block moved; preview again")
                end = _le(cur, pos + len(block_text))
                new_line = (f"{indent}title:{to} = {{ set_de_jure_liege_title = title:{parent} }}"
                            f" # LR {time.strftime('%Y-%m-%d')}: into {parent} like {op.get('like', '')} (title history editor)")
                f['new_text'] = cur[:end] + '\n' + new_line + cur[end:]
                notes.append(f"{op['file']}: {to} placed under {parent}, after {anchor}'s move")
                continue
            if kind == 'gen_edit':
                f = get(op['file'])
                if op['old'] not in f['new_text']:
                    raise ValueError(f"{op['file']}: expected text not found; the generator data changed")
                f['new_text'] = f['new_text'].replace(op['old'], op['new'], 1)
                if op.get('run') and op['run'] not in gen_runs:
                    gen_runs.append(op['run'])
                continue
            if kind == 'filler':
                p = op['filler']
                cid = p['id']
                if cid in ch.c or cid in new_chars:
                    raise ValueError(f'character {cid} already exists')
                if not KEY_RE.match(cid):
                    raise ValueError(f'bad character id {cid}')
                for k in ('culture', 'faith'):
                    if not p.get(k):
                        warnings.append(f'filler {cid}: no {k}')
                f = get(FILLER_FILE)
                if f.get('new') and not f['new_text']:
                    f['new_text'] = '# Filler lords made by the Lux Renata Title History Editor (title_history_editor/).\n\n'
                f['new_text'] += filler_text(p, '\n')
                new_chars[cid] = p
                notes.append(f"new filler character {cid} ({p['name']}, {p.get('culture')}, {p.get('faith')}, born {p['birth']})")
                continue
            key, field = op['title'], op['field']
            if not KEY_RE.match(key) or (key not in m.titles and key not in created):
                raise ValueError(f'unknown title {key}')
            if field not in FIELDS:
                raise ValueError(f'field {field} not editable')
            value = str(op.get('value', '')).strip()
            if kind == 'set':
                if not value or not KEY_RE.match(value):
                    raise ValueError(f'{key}: empty or bad value')
                if field == 'holder':
                    if value == '0' and key[0] == 'c':
                        raise ValueError(f'{key}: a landed county can\'t have holder = 0 in history; give it another holder instead')
                    if value != '0':
                        if value not in ch.c and value not in new_chars:
                            raise ValueError(f'{key}: no character {value}')
                        if value in ch.c:
                            s = ch.status(value, date)
                            if s:
                                warnings.append(f'{key}: {value} is {s} at {dstr(date)}')
                    if value == '0':
                        st_ = states.setdefault(date, State(date))
                        vass = [t for t in st_.holder if t != key and timeline().liege(t, date) == key]
                        if vass:
                            warnings.append(f'{key}: {len(vass)} held titles still name it as liege at {dstr(date)} '
                                            f'({", ".join(sorted(vass)[:6])}{" …" if len(vass) > 6 else ""}); tiger reports a liege with no holder')
                else:
                    if value != '0':
                        if value not in m.titles and value not in created:
                            raise ValueError(f'{key}: no title {value}')
                        if field == 'liege':
                            st_ = states.setdefault(date, State(date))
                            if not st_.holder.get(value) and not any(
                                    o.get('op') == 'set' and o.get('title') == value and o.get('field') == 'holder'
                                    and o.get('value') != '0' and pdate(o['date']) <= date for o in ops):
                                warnings.append(f'{key}: liege {value} has no holder at {dstr(date)} (tiger error)')
                        if TIER_ORDER.get(value[0], 0) <= TIER_ORDER.get(key[0], 0):
                            (errors if field == 'de_jure_liege' else warnings).append(
                                f'{key}: {field} {value} is not a higher tier')
                            if field == 'de_jure_liege':
                                continue
                    elif field == 'de_jure_liege':
                        warnings.append(f'{key}: de_jure_liege = 0 makes it de jure independent')
            blocks = m.hist_blocks.get(key, [])
            if len(blocks) > 1:
                raise ValueError(f'{key} has {len(blocks)} history blocks ({", ".join(f"{a}:{b}" for a, b in blocks)}); merge them first')
            if blocks:
                rel = blocks[0][0]
                f = get(rel)
                if kind == 'set':
                    f['new_text'], note = op_set(f['new_text'], key, date, field, value)
                elif kind == 'remove':
                    f['new_text'], note = op_remove(f['new_text'], key, date, field, op.get('value') or None)
                else:
                    raise ValueError(f'unknown op {kind}')
            else:
                if kind != 'set':
                    raise ValueError(f'{key} has no history block')
                rel = op.get('block_file') or file_overrides.get(key) or choose_file(key, field, value, date)
                if not rel:
                    raise ValueError(f'{key} has no history block and no file could be chosen; give one')
                if not rel.startswith('history/titles/') or '..' in rel:
                    raise ValueError(f'{rel}: not under history/titles')
                f = get(rel)
                if f.get('new') and not f['new_text'].strip():
                    f['new_text'] = (f"# Title history made by the Lux Renata Title History Editor (title_history_editor/), "
                                     f"{time.strftime('%Y-%m-%d')}.\n")
                if find_blocks(f['new_text'], key):
                    f['new_text'], note = op_set(f['new_text'], key, date, field, value)
                else:
                    f['new_text'], note = op_new_block(f['new_text'], key, date, field, value)
                    warnings.append(f'{key} had no history block: a new one goes into {rel}')
            notes.append(note)
        except (ValueError, KeyError) as e:
            errors.append(str(e))
    out = {}
    for rel, f in files.items():
        if f['new_text'] == f['text']:
            continue
        diff = ''.join(difflib.unified_diff(f['text'].splitlines(True), f['new_text'].splitlines(True),
                                            'a/' + rel, 'b/' + rel, n=2))
        out[rel] = {'hash': f['hash'], 'new': bool(f.get('new')), 'diff': diff,
                    'bom': f['bom'], 'crlf': f['crlf']}
    if TYPES_GEN in gen_runs:  # last: it re-adds the `type =` lines other generators' landed_titles files lose
        gen_runs.remove(TYPES_GEN)
        gen_runs.append(TYPES_GEN)
        # LR 2026-11-22 (user): then the realm-name rule's own-name lists, which read the types and landed titles
        if OWN_NAME_GEN in gen_runs:
            gen_runs.remove(OWN_NAME_GEN)
        gen_runs.append(OWN_NAME_GEN)
    if gen_runs:
        notes.append('after writing, reruns ' + ', '.join(gen_runs) + ' (its output files are backed up first)')
    return {'files': out, 'notes': notes, 'errors': errors, 'warnings': warnings, '_files': files, '_gen': gen_runs}


def apply(ops, hashes, file_overrides=None):
    with _lock:
        pl = plan(ops, file_overrides)
        if pl['errors']:
            return {'ok': False, 'errors': pl['errors']}
        for rel, info in pl['files'].items():
            if hashes.get(rel) != info['hash']:
                return {'ok': False, 'errors': [f'{rel} changed since the preview; preview again']}
        stamp = time.strftime('%Y%m%d-%H%M%S')
        if os.path.exists(os.path.join(BACKUPS, stamp)):
            stamp += f'-{int(time.time() * 1000) % 1000:03d}'
        written = []
        undo = []
        for rel, info in pl['files'].items():
            f = pl['_files'][rel]
            p = fpath(rel)
            if not f.get('new'):
                b = os.path.join(BACKUPS, stamp, rel.replace('@tools/', 'tools/'))
                os.makedirs(os.path.dirname(b), exist_ok=True)
                shutil.copy2(p, b)
            data = encode(f, f['new_text'])
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, 'wb') as fh:
                fh.write(data)
            written.append(rel)
            undo.append({'path': p, 'rel': rel, 'backup': None if f.get('new') else b,
                         'after': hashlib.sha1(data).hexdigest()})
        gen_out = []
        for g in pl.get('_gen', []):
            r = run_generator(g, stamp)
            gen_out.append(r)
            for o in r.get('changed', []):
                gp = os.path.join(MOD, o)
                gb = os.path.join(BACKUPS, stamp, 'generator_outputs', o)
                prev = next((u for u in undo if os.path.normcase(os.path.normpath(u['path'])) ==
                             os.path.normcase(os.path.normpath(gp))), None)
                if prev:  # written by this plan or an earlier generator: keep its backup, move its 'after' on
                    prev['after'] = hashlib.sha1(open(gp, 'rb').read()).hexdigest()
                    continue
                undo.append({'path': gp, 'rel': o, 'backup': gb if os.path.exists(gb) else None,
                             'after': hashlib.sha1(open(gp, 'rb').read()).hexdigest()})
        with open(LOG, 'a', encoding='utf-8') as fh:
            fh.write(json.dumps({'time': stamp, 'ops': ops, 'files': written, 'notes': pl['notes'], 'generators': gen_out,
                                 'undo': undo}, ensure_ascii=False) + '\n')
        model(force=True)
        chars(force=True)
        try:
            import chars_edit
            chars_edit.reload()
        except Exception:
            pass
        bad = [g for g in gen_out if not g['ok']]
        return {'ok': not bad, 'written': written + [w for g in gen_out for w in g.get('changed', [])],
                'backup': os.path.join(BACKUPS, stamp) if written else None,
                'notes': pl['notes'] + [g['summary'] for g in gen_out], 'warnings': pl['warnings'],
                'errors': [g['summary'] for g in bad]}


# ---------------------------------------------------------------- title set scout
_layout, _layout_sig = None, None


def effect_dejure_edges():
    """Static de jure moves in scripted effects, decisions and events: `title:X = { set_de_jure_liege_title = title:Y }`.
    Returns {child: [(parent, file, line)]}."""
    global _layout, _layout_sig
    files = []
    for sub in ('common/scripted_effects', 'common/decisions', 'events', 'common/on_action', 'common/scripted_triggers'):
        files += list(M._walk(MOD, sub))
    sig = hash(tuple(sorted((p, os.path.getmtime(p)) for p in files)))
    with _lock:
        if _layout is not None and sig == _layout_sig:
            return _layout
        out = defaultdict(list)
        for p in files:
            text = pdx.read(p)
            if 'set_de_jure_liege_title' not in text:
                continue
            try:
                nodes = pdx.parse(text)
            except Exception:
                continue
            r = M.rel(p)

            def walk(ns):
                for n in ns:
                    if not n.is_block:
                        continue
                    if n.key and n.key.startswith('title:'):
                        for c in n.value:
                            if c.key == 'set_de_jure_liege_title' and not c.is_block and c.value.startswith('title:'):
                                out[n.key[6:]].append((c.value[6:], r, c.line))
                    walk(n.value)
            walk(nodes)
        _layout, _layout_sig = dict(out), sig
        return _layout


_script_titles, _script_sig = None, None


def script_titles():
    """Titles named as `title:X` in decisions, scripted effects and events, leaving out the generated title-set map
    tags, set triggers and static set_de_jure_liege_title lines (already counted as layout edges)."""
    global _script_titles, _script_sig
    files = []
    for sub in ('common/decisions', 'common/scripted_effects', 'events'):
        files += [p for p in M._walk(MOD, sub) if 'title_set_map' not in p]
    sig = hash(tuple(sorted((p, os.path.getmtime(p)) for p in files)))
    with _lock:
        if _script_titles is not None and sig == _script_sig:
            return _script_titles
        out = set()
        pat = re.compile(r"title:([\w\-']+)")
        # static de jure lines and set-membership marks (title:X = { set_variable = LR_<set>_title }) place nothing
        skip = re.compile(r"title:[\w\-']+\s*=\s*\{\s*(?:set_de_jure_liege_title\s*=\s*title:[\w\-']+|"
                          r"set_variable\s*=\s*\{?\s*(?:name\s*=\s*)?LR_\w+_title\s*\}?)\s*\}")
        for p in files:
            text = skip.sub('', pdx.read(p))
            out.update(pat.findall(text))
        _script_titles, _script_sig = out, sig
        return out


def set_list():
    m = model()
    out = []
    for s, d in sorted(m.sets.items()):
        ts = d['titles']
        top = max(ts, key=lambda t: (TIER_ORDER.get(t[0], 0), t), default=None)
        out.append({'id': s, 'n': len(ts), 'top': top, 'top_name': m.name(top) if top else None,
                    'tiers': dict(Counter(t[0] for t in ts))})
    return out


@pinned
def set_scout(sid, rid, date):
    """Where each region county sits in title set `sid`, plus structural gaps of the set.
    Set layout edges come from history de_jure_liege entries whose liege is a set title (latest wins) and from
    static set_de_jure_liege_title effects; counties with no set-layout edge climb their de jure chain at `date`
    until they reach a set title (sets that reuse existing duchies)."""
    m = model()
    if not collection_exists(sid):
        raise ValueError(f'unknown title set {sid}')
    members = collection_members(sid)
    is_group = (_coll(sid) or {}).get('source') == 'group'   # a history layer (warlord, base, classical...)
    eff_all = effect_dejure_edges()
    edges = defaultdict(dict)   # child -> {parent: [sources]}
    for child, entries in m.dejure.items():
        for d, val, f, l in entries:
            if val in members:
                # a title outside the set only links into it while that placement lasts: a later entry with another
                # liege ends it (e_eastern_roman_empire under h_eastern_roman_empire 5364-5641 must not pull Croatia in)
                # (only for e_/h_ titles: counties and duchies leave their set at its end and must still count)
                if child[0] in 'eh' and child not in members and any(d2 > d and v2 != val for d2, v2, _f2, _l2 in entries):
                    continue
                edges[child].setdefault(val, []).append(f'{f}:{l} ({dstr(d)})')
    for child, lst in eff_all.items():
        for par, f, l in lst:
            if par in members:
                edges[child].setdefault(par, []).append(f'{f}:{l}')

    def set_parent(t):
        ps = edges.get(t)
        if not ps:
            return None
        return sorted(ps)[0] if len(ps) == 1 else max(ps, key=lambda p: len(ps[p]))

    memo = {}

    def up(x, depth=0):
        """Members on the best path upward from x (lowest-tier member first), or []. Parents tried: the set's own
        edges, every static effect move, then the de jure liege at the date."""
        if x in memo:
            return memo[x]
        if depth > 7:
            return []
        memo[x] = []  # guards against cycles
        cands = list(edges.get(x, {}))
        for pp, _f, _l in eff_all.get(x, []):
            if pp not in cands:
                cands.append(pp)
        dj = m.dejure_at(x, date)[0]
        if dj and dj not in cands:
            cands.append(dj)
        best = []
        for pp in cands:
            r = [pp] + up(pp, depth + 1) if pp in members else up(pp, depth + 1)
            if r and (not best or (TIER_ORDER.get(r[0][0], 9), -len(r)) < (TIER_ORDER.get(best[0][0], 9), -len(best))):
                best = r
        memo[x] = best
        return best

    def chain(c):
        """[lowest set title, ..., top] for a county, or []."""
        return up(c)

    meta, _ = region_build(rid)
    res = {'set': sid, 'chain': [], 'titles': {}}
    used = set()
    for c in meta['counties']:
        ch = chain(c['key'])
        res['chain'].append(ch)
        used.update(ch)
    top_tier = max(TIER_ORDER.get(t[0], 0) for t in members)
    issues = []
    for t in sorted(members, key=lambda t: (-TIER_ORDER.get(t[0], 0), t)):
        if t not in m.titles:
            issues.append({'kind': 'undefined', 'title': t, 'msg': 'set member is not a landed title'})
            continue
        ps = edges.get(t, {})
        if is_group:
            # history layers change over time: only two different lieges on the same date is a conflict
            byd = defaultdict(set)
            for d_, v_, _f, _l in m.dejure.get(t, []):
                if v_ in members:
                    byd[d_].add(v_)
            clash = {d_: vs for d_, vs in byd.items() if len(vs) > 1}
            if clash:
                issues.append({'kind': 'conflict', 'title': t, 'msg': 'two set lieges on the same date: ' +
                               '; '.join(f'{dstr(d_)}: {", ".join(sorted(vs))}' for d_, vs in sorted(clash.items()))})
        elif len(ps) > 1:
            issues.append({'kind': 'conflict', 'title': t, 'msg': 'set liege given more than once: ' +
                           '; '.join(f'{p} ({", ".join(v[:2])})' for p, v in sorted(ps.items()))})
        if not is_group and TIER_ORDER.get(t[0], 0) < top_tier and not ps:
            # a liege from any source counts (sets stack: missatica duchies sit under the Frankish regna)
            others = sorted({p for p, _f, _l in eff_all.get(t, [])} |
                            {v for _d, v, _f, _l in m.dejure.get(t, []) if v != '0'})
            if not others and not m.dejure_at(t, date)[0]:
                issues.append({'kind': 'no_liege', 'title': t, 'msg': 'no de jure liege in history or effects: it is never placed under anything'})
    # set titles with no counties anywhere (not just this region)
    reach = set()
    for k, t in m.titles.items():
        if t.tier == 'c':
            reach.update(chain(k))
    # a title counts as used when anything is ever placed under it (history at any date, an effect, or landed nesting);
    # sets can hold alternative layouts (Roman provinces and dioceses), so the one path per county above is not enough
    has_child = set()
    for _c, entries in m.dejure.items():
        for _d, v, _f, _l in entries:
            has_child.add(v)
    for _c, lst in eff_all.items():
        for v, _f, _l in lst:
            has_child.add(v)
    for k, tt in m.titles.items():
        if tt.parent:
            has_child.add(tt.parent)
    for t in sorted(members):
        if t in m.titles and t not in reach and t not in has_child:
            if TIER_ORDER.get(t[0], 0) == top_tier and not is_group:
                issues.append({'kind': 'top_by_decision', 'title': t,
                               'msg': 'top title: no static de jure path reaches it (attached by a decision or a dynamic effect)'})
            elif t in script_titles():
                issues.append({'kind': 'by_script', 'title': t,
                               'msg': 'empty in history; filled only by a decision or effect that uses scopes or lists (e.g. a restoration step)'})
            else:
                issues.append({'kind': 'empty', 'title': t, 'msg': 'no county reaches it'})
    # per-county status: in = full chain to the set's top tier; short = stops below it;
    # top = reaches only the top title (outside the set's lower layout); '' = not in the set
    # when the top title is only attached by decision, judge chains against the highest tier counties do reach
    eff_top = max((TIER_ORDER.get(x[0], 0) for x in reach & members), default=top_tier)
    lower = any(TIER_ORDER.get(x[0], 0) < eff_top for x in members)
    st_ = []
    for ch in res['chain']:
        if not ch:
            st_.append('')
        elif is_group:
            st_.append('in')   # history layers have uneven tops (warlord realms stop at kingdom or empire)
        elif lower and all(TIER_ORDER.get(x[0], 0) >= eff_top for x in ch):
            st_.append('top')
        elif max(TIER_ORDER.get(x[0], 0) for x in ch) < eff_top:
            st_.append('short')
        else:
            st_.append('in')
    res['status'] = st_
    res['top_tier'] = [k for k, v in TIER_ORDER.items() if v == top_tier][0]
    res['is_group'] = is_group
    reg = registry()
    era = next((e for e in reg['eras'] if e['id'] == (_coll(sid) or {}).get('era')), None)
    # a collection can carry its own date inside its era (the Bronze Age layer sits at 1700 in the Primordial and Bronze Age)
    cdate = (_coll(sid) or {}).get('date')
    zc = zone_counties(sid)
    if any(zc.values()):
        res['zones'] = {z: (_coll(sid) or {}).get('zones', {}).get(z) or [] for z in ZONES}
        res['zone'] = [1 if c['key'] in zc['homeland'] else 2 if c['key'] in zc['height'] else
                       3 if c['key'] in zc['hypothetical'] else 0 for c in meta['counties']]
    res['future'] = bool((_coll(sid) or {}).get('future'))
    res['era'] = {'id': era['id'], 'name': era['name'], 'date': cdate or era.get('date')} if era else (
        {'id': '', 'name': '', 'date': cdate} if cdate else None)
    for t in used | members:
        if t in m.titles or t in members:
            res['titles'][t] = title_brief(t)
    res['issues'] = issues
    res['members'] = len(members)
    return res



# ---------------------------------------------------------------- adding a county to a title set ("add like a neighbour")
FRANKISH_GEN = 'tools/register_frankish_sets.py'
FRANKISH_GEN_FILE = 'common/scripted_effects/LR_frankish_title_set_effects.txt'
FRANKISH_GEN_SETS = ('frankish', 'german', 'missatica')
GEN_OUTPUTS = {FRANKISH_GEN: [
    'common/landed_titles/02_LR_frankish_regna.txt', 'common/scripted_triggers/LR_frankish_title_set_triggers.txt',
    FRANKISH_GEN_FILE, 'common/decisions/Lux Renata/00_Culture/Gaul/LR_frankish_regna_decisions.txt',
    'common/decisions/Lux Renata/00_Culture/Germania/LR_carolingian_regna_decisions.txt',
    'common/decisions/Lux Renata/00_Culture/Germania/LR_german_regna_decisions.txt',
    'common/decisions/Lux Renata/00_Culture/Germania/LR_frankish_crown_decisions.txt',
    'common/modifiers/LR_frankish_title_set_modifiers.txt', 'common/opinion_modifiers/LR_frankish_title_set_opinions.txt',
    'localization/english/titles/LR_frankish_title_sets_l_english.yml']}
# LR 2026-11-22 (user): title set -> vanilla title type. Reruns after every registry save, new title and set add, and
# always LAST: it writes `type =` lines into common/landed_titles, which other generators (Frankish) rewrite.
TYPES_GEN = 'tools/title_types_from_registry.py'
GEN_ARGS = {TYPES_GEN: ['--write']}
TYPES_GEN_OPS = ('set_add', 'create_title', 'registry_save', 'set_create')
# LR 2026-11-22 (user): definite-name and administrative-set lists for the realm-name rule (lr_dynastic_realm_names).
# Runs right after TYPES_GEN, since it reads the `type =` lines and definite_form in common/landed_titles.
OWN_NAME_GEN = 'tools/dynastic_realm_names/gen_own_name_triggers.py'
GEN_OUTPUTS[OWN_NAME_GEN] = ['common/scripted_triggers/LR_dynastic_realm_name_own_name_triggers.txt']


def gen_outputs(rel):
    if rel == TYPES_GEN:
        lt = os.path.join(MOD, 'common/landed_titles')
        return ['common/title_types/LR_title_set_types.txt',
                'common/customizable_localization/LR_title_set_line_custom_loc.txt',
                'localization/english/LR_title_set_types_l_english.yml',
                # 2026-11-24: the generator also writes the creation-gate list (republic rank-up); undo must restore it
                'common/scripted_triggers/LR_title_creation_gate_list_triggers.txt'] + sorted(
            'common/landed_titles/' + f for f in os.listdir(lt) if f.endswith('.txt'))
    return GEN_OUTPUTS.get(rel, [])


def run_generator(rel, stamp):
    """Back up a generator's outputs, run it, and report which of them changed."""
    import subprocess
    if not os.path.isfile(os.path.join(ROOT, rel)):
        return {'ok': False, 'changed': [], 'summary': f'{rel}: not run; this needs the LR workspace tools folder '
                                                      '(set LR_WORKSPACE to it)'}
    outs = gen_outputs(rel)
    before = {}
    for o in outs:
        p = os.path.join(MOD, o)
        if os.path.exists(p):
            b = os.path.join(BACKUPS, stamp, 'generator_outputs', o)
            os.makedirs(os.path.dirname(b), exist_ok=True)
            shutil.copy2(p, b)
            before[o] = open(p, 'rb').read()
    r = subprocess.run([sys.executable, os.path.join(ROOT, rel)] + GEN_ARGS.get(rel, []), cwd=ROOT, capture_output=True,
                       env={**os.environ, 'PYTHONIOENCODING': 'utf-8'}, timeout=600)
    ok = r.returncode == 0
    changed = [o for o in outs if os.path.exists(os.path.join(MOD, o))
               and open(os.path.join(MOD, o), 'rb').read() != before.get(o)]
    tail = (r.stdout.decode('utf-8', 'replace').strip().splitlines()[-1:] +
            r.stderr.decode('utf-8', 'replace').strip().splitlines()[-3:])
    return {'ok': ok, 'changed': changed,
            'summary': f"{rel}: {'ran' if ok else 'FAILED'}; changed "
                       f"{', '.join(os.path.basename(c) for c in changed) or 'nothing'}"
                       + ('' if ok else ' | ' + ' / '.join(tail))}


def _frankish_gen():
    import importlib.util
    spec = importlib.util.spec_from_file_location('register_frankish_sets_live', os.path.join(ROOT, FRANKISH_GEN))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _list_append_edit(text, start_pat, part):
    """The first [...] list after start_pat with "part" appended: returns (old, new) snippets."""
    i = text.find(start_pat)
    if i < 0:
        raise ValueError(f'generator data: {start_pat} not found')
    a = text.index('[', i)
    b = text.index(']', a)
    if f'"{part}"' in text[a:b + 1]:
        raise ValueError(f'"{part}" is already in {start_pat}')
    return text[i:b + 1], text[i:b] + f', "{part}"]'


def expand_set_add(op):
    """{op: set_add, set, county, like} -> edits that place `county` where neighbour `like` sits in the set's layout.
    Returns (ops, notes, warnings)."""
    m = model()
    sid, H, N = op['set'], op['county'], op['like']
    if not collection_exists(sid):
        raise ValueError(f'unknown title set {sid}')
    for k in (H, N):
        if k not in m.titles or k[0] != 'c':
            raise ValueError(f'{k} is not a county')
    members = collection_members(sid)
    today = dstr((6066, 1, 1))
    notes, warns, out = [], [], []
    eff_all = effect_dejure_edges()

    if sid in FRANKISH_GEN_SETS:
        # the Frankish generator works by whole 1066 duchies: add H's duchy where N's duchy sits
        g = _frankish_gen()
        DH, DN = m.dejure_at(H, (6066, 1, 1))[0], m.dejure_at(N, (6066, 1, 1))[0]
        if not DH or not DN:
            raise ValueError(f'{H} or {N} has no 1066 duchy')
        ph, pn = DH[2:], DN[2:]
        if any(ph in v[5] for v in g.REGNA.values()):
            raise ValueError(f'{DH} is already in a regnum')
        rk = next((k for k, v in g.REGNA.items() if pn in v[5]), None)
        mk = next((k for k, v in g.MISSATICA.items() if pn in v[4]), None)
        if not rk or not mk:
            raise ValueError(f'{DN} ({N}) is not in a regnum and missaticum of the generator')
        side = g.REGNA[rk][2]
        src = '@tools/register_frankish_sets.py'
        text = read_file(src)['text']
        o, n = _list_append_edit(text, f'"{rk}": (', ph)
        out.append({'op': 'gen_edit', 'date': today, 'file': src, 'old': o, 'new': n, 'run': FRANKISH_GEN})
        o, n = _list_append_edit(text, f'"{mk}": (', ph)
        out.append({'op': 'gen_edit', 'date': today, 'file': src, 'old': o, 'new': n, 'run': FRANKISH_GEN})
        gm = read_file('@tools/german_set_map.py')
        if gm:
            rname = g.REGNA[rk][0]
            mname = g.MISSATICA[mk][1]
            mname = mname[4].upper() + mname[5:] if mname.startswith('the ') else mname
            for pat in (f'    "{rname}": [', f'    "{mname}": ("'):
                if pat in gm['text']:
                    o, n = _list_append_edit(gm['text'], pat, ph)
                    out.append({'op': 'gen_edit', 'date': today, 'file': '@tools/german_set_map.py', 'old': o, 'new': n})
        cj = '@tools/' + ('german_set_counties.json' if side == 'germ' else 'frankish_sets_counties.json')
        f = read_file(cj)
        data = json.loads(f['text'])
        cs = sorted(c for c, t in m.titles.items() if t.tier == 'c' and m.dejure_at(c, (6066, 1, 1))[0] == DH)
        for c in cs:
            data[c] = {'duchy': DH, 'kingdom': m.dejure_at(DH, (6066, 1, 1))[0], 'name': m.name(c) or c}
        ind = 0 if f['text'].startswith('{\n"') else None
        new_text = json.dumps(data, ensure_ascii=False, indent=ind) + ('\n' if f['text'].endswith('\n') else '')
        out.append({'op': 'gen_edit', 'date': today, 'file': cj, 'old': f['text'], 'new': new_text})
        notes.append(f"{sid}: the generator works by whole 1066 duchies, so all of {DH} goes in: "
                     f"{', '.join(m.name(c) or c for c in cs)} -> {g.REGNA[rk][0]} and {g.MISSATICA[mk][1]} "
                     f"(like {m.name(N) or N})")
        return out, notes, warns

    if _placed(H, members, eff_all):
        raise ValueError(f'{H} is already placed in set {sid}; nothing to add (if the scout still shows it as a hole, '
                         f'press Reload mod)')
    mode = op.get('mode') or 'county'
    out = copy_placement(H, N, members, eff_all, notes, warns, today)
    if not out and mode == 'county':
        # Lux Renata: counties go into (set) duchies. N is in the set through a title of its own that the set moves
        # (its duchy, usually): put H under that title, next to its placement.
        for tier_ in ('d', 'k'):
            XN = m.ancestor_at(N, (6066, 1, 1), tier_)
            if not XN or not _placed(XN, members, eff_all):
                continue
            if m.ancestor_at(H, (6066, 1, 1), tier_) == XN:
                raise ValueError(f'{H} is already in {XN} like {N}')
            if tier_ != 'd':
                warns.append(f'{N} sits in the set through the {M.TIER_NAME[tier_]} {XN}, not a duchy; {H} would go '
                             f'straight under a {M.TIER_NAME[tier_]}, which the game ignores for counties')
                continue
            for P, f, l in eff_all.get(XN, []):
                reaches = P in members or any(pp in members for pp, _f, _l in eff_all.get(P, []))
                if reaches and f != FRANKISH_GEN_FILE:
                    out.append({'op': 'effect_place', 'date': today, 'file': f, 'line': l, 'anchor': XN,
                                'title': H, 'parent': XN, 'like': N})
            for d_, v_, _f, _l in sorted(m.dejure.get(XN, [])):
                if v_ in members:
                    out.append({'op': 'set', 'title': H, 'date': dstr(d_), 'field': 'de_jure_liege', 'value': XN})
            if out:
                notes.insert(0, f'{H} goes into {m.name(XN) or XN} ({XN}), the duchy {N} sits in within set {sid}; '
                                f'only this county moves')
                break
    if not out and mode == 'duchy':
        # move H's whole title of the tier through which N is in the set, placed the same way
        for tier_ in ('d', 'k', 'e'):
            XN, XH = m.ancestor_at(N, (6066, 1, 1), tier_), m.ancestor_at(H, (6066, 1, 1), tier_)
            if not XN or not XH:
                continue
            got = copy_placement(XH, XN, members, eff_all, notes, warns, today) if XH != XN else []
            if XH == XN and _placed(XN, members, eff_all):
                raise ValueError(f'{H} is in {XN} like {N}, and {XN} is already placed in set {sid}; '
                                 f'its own move must be overridden somewhere (check the scout chain)')
            if got:
                cs = sorted(c for c, tt in m.titles.items() if tt.tier == 'c' and m.ancestor_at(c, (6066, 1, 1), tier_) == XH)
                notes.insert(0, f'{N} is in set {sid} through its {M.TIER_NAME.get(tier_, tier_)} {XN}, so all of {XH} '
                                f'goes in the same way ({len(cs)} counties: {", ".join(m.name(c) or c for c in cs[:12])}'
                                f'{" …" if len(cs) > 12 else ""})')
                out = got
                break
    if not out:
        raise ValueError(f'{N} has no set placement to copy for {H} (set {sid}): neither it nor its duchy or kingdom '
                         f'is moved into the set by history or a static effect')
    return out, notes, warns


def _placed(X, members, eff_all):
    m = model()
    if any(v in members for _d, v, _f, _l in m.dejure.get(X, [])):
        return True
    return any(P in members or any(pp in members for pp, _f, _l in eff_all.get(P, [])) for P, _f, _l in eff_all.get(X, []))


def copy_placement(H, N, members, eff_all, notes, warns, today):
    """Edits that give title H the set placement title N has: N's history entries into the set (and N's way out of
    the layout after them), and a copy of each of N's static effect moves into the set."""
    m = model()
    out = []
    # history: copy N's set entries, and N's way out of the layout if H would otherwise stay in it
    hist_n = sorted((d, v) for d, v, _f, _l in m.dejure.get(N, []))
    hist_h = sorted((d, v) for d, v, _f, _l in m.dejure.get(H, []))
    for i, (d, v) in enumerate(hist_n):
        if v not in members:
            continue
        if any(dd == d and vv in members for dd, vv in hist_h):
            warns.append(f'{H} already has a set entry at {dstr(d)}')
            continue
        out.append({'op': 'set', 'title': H, 'date': dstr(d), 'field': 'de_jure_liege', 'value': v})
        nxt = hist_n[i + 1] if i + 1 < len(hist_n) else None
        h_next = next((dd for dd, _vv in hist_h if dd > d), None)
        if nxt and nxt[1] not in members and (h_next is None or h_next > nxt[0]):
            out.append({'op': 'set', 'title': H, 'date': dstr(nxt[0]), 'field': 'de_jure_liege', 'value': nxt[1]})
            notes.append(f'{H}: also leaves the layout at {dstr(nxt[0])} like {N} (-> {nxt[1]})')
    # effects: a line for H after each of N's set placements
    h_files = {f for _p, f, _l in eff_all.get(H, [])}
    for P, f, l in eff_all.get(N, []):
        reaches = P in members or any(pp in members for pp, _f, _l in eff_all.get(P, []))
        if not reaches or f == FRANKISH_GEN_FILE:
            continue
        if f in h_files:
            warns.append(f'{H} already has a de jure move in {f}; not adding another')
            continue
        out.append({'op': 'effect_insert', 'date': today, 'file': f, 'line': l, 'like': N, 'county': H})
    return out



# ---------------------------------------------------------------- undo, reload, open in file, exports
def _log_entries():
    out = []
    if os.path.exists(LOG):
        for line in open(LOG, encoding='utf-8'):
            line = line.strip()
            if line:
                try:
                    out.append(json.loads(line))
                except ValueError:
                    pass
    return out


def undo_info():
    """The newest editor write that can still be undone (has undo data and was not undone yet)."""
    entries = _log_entries()
    undone = {e['undo_of'] for e in entries if e.get('undo_of')}
    for e in reversed(entries):
        if e.get('undo') and e['time'] not in undone:
            return {'time': e['time'], 'files': [u['rel'] for u in e['undo']], 'notes': e.get('notes', [])[:12],
                    'ops': len(e.get('ops', []))}
        if e.get('undo_of') is None and e.get('undo') is None and e.get('files'):
            continue
    return None


def undo_last():
    """Restore every file of the last write from its backup (a file the write created is deleted). Refuses when a
    file has changed since that write, so later edits are never overwritten."""
    with _lock:
        info = undo_info()
        if not info:
            return {'ok': False, 'errors': ['nothing to undo']}
        e = next(x for x in reversed(_log_entries()) if x.get('time') == info['time'] and x.get('undo'))
        changed = []
        for u in e['undo']:
            cur = hashlib.sha1(open(u['path'], 'rb').read()).hexdigest() if os.path.exists(u['path']) else None
            if cur != u['after']:
                changed.append(u['rel'])
        if changed:
            return {'ok': False, 'errors': ['changed since that write, so it is not undone: ' + ', '.join(changed)]}
        stamp = time.strftime('%Y%m%d-%H%M%S') + '_undo'
        restored = []
        for u in e['undo']:
            keep = os.path.join(BACKUPS, stamp, u['rel'].replace('@tools/', 'tools/'))
            os.makedirs(os.path.dirname(keep), exist_ok=True)
            shutil.copy2(u['path'], keep)          # the undone version is kept too
            if u['backup']:
                shutil.copy2(u['backup'], u['path'])
                restored.append(u['rel'])
            else:
                os.remove(u['path'])
                restored.append(u['rel'] + ' (deleted: the write created it)')
        with open(LOG, 'a', encoding='utf-8') as fh:
            fh.write(json.dumps({'time': stamp, 'undo_of': e['time'], 'files': restored}, ensure_ascii=False) + '\n')
        reload_all()
        return {'ok': True, 'undone': e['time'], 'restored': restored, 'kept': os.path.join(BACKUPS, stamp)}


def reload_all():
    """Re-read the mod now (after edits made outside the editor)."""
    global _prov, _namelists
    model(force=True)
    chars(force=True)
    _prov = None
    _namelists = {}
    return {'ok': True, 'titles': len(model().titles), 'characters': len(chars().c)}


def open_in_editor(rel, line=1):
    """Open a mod (or @tools/) file at a line: VS Code if installed, else Notepad++, else the default program."""
    import subprocess
    p = os.path.normpath(fpath(rel))
    if not p.startswith(os.path.normpath(MOD)) and not p.startswith(os.path.normpath(os.path.join(ROOT, 'tools'))):
        raise ValueError('only files of the mod or the tools folder can be opened')
    if not os.path.exists(p):
        raise ValueError(f'{rel} does not exist')
    line = max(1, int(line or 1))
    code = shutil.which('code') or shutil.which('code.cmd')
    if code:
        subprocess.Popen([code, '-g', f'{p}:{line}'], shell=code.lower().endswith('.cmd'))
        return {'ok': True, 'with': 'VS Code'}
    npp = r'C:/Program Files/Notepad++/notepad++.exe'
    if os.path.exists(npp):
        subprocess.Popen([npp, f'-n{line}', p])
        return {'ok': True, 'with': 'Notepad++'}
    os.startfile(p)
    return {'ok': True, 'with': 'the default program'}


EXPORTS = os.path.join(HERE, 'exports')


def save_export(name, data, kind):
    """Save an export (PNG from a data URL, or CSV text) into title_history_editor/exports/."""
    import base64
    os.makedirs(EXPORTS, exist_ok=True)
    safe = re.sub(r'[^\w\-.]+', '_', name)[:80] or 'export'
    fn = os.path.join(EXPORTS, f"{time.strftime('%Y%m%d-%H%M%S')}_{safe}")
    if kind == 'png':
        if not data.startswith('data:image/png;base64,'):
            raise ValueError('not a PNG')
        fn += '.png'
        open(fn, 'wb').write(base64.b64decode(data.split(',', 1)[1]))
    else:
        fn += '.csv'
        open(fn, 'w', encoding='utf-8-sig', newline='').write(data)   # BOM so Excel reads UTF-8
    return {'ok': True, 'path': fn}


def open_exports():
    os.makedirs(EXPORTS, exist_ok=True)
    os.startfile(EXPORTS)
    return {'ok': True}



def copy_to_clipboard(text):
    """Put text on the Windows clipboard (the app's browser pane may block the page's clipboard access)."""
    import subprocess
    text = str(text)[:2000]
    subprocess.run(['clip'], input=text.encode('utf-16le'), check=True, timeout=10)
    return {'ok': True}



# ---------------------------------------------------------------- creating a new title for a set ("Create" tab)
TSM_GENS = ['tools/gen_title_set_map.py', 'tools/gen_title_set_preview.py']
GEN_OUTPUTS['tools/gen_title_set_map.py'] = ['common/scripted_effects/LR_title_set_map_generated_effects.txt',
                                             'common/scripted_triggers/LR_title_set_map_generated_triggers.txt']
GEN_OUTPUTS['tools/gen_title_set_preview.py'] = ['common/scripted_effects/LR_title_set_map_preview_effects.txt',
                                                 'common/scripted_guis/LR_title_set_map_preview_scripted_guis.txt']


def _is_generated(text):
    head = text[:400].lower()
    return 'generated by' in head and 'do not edit' in head


def _top_block(text, key):
    """(start of the block's first line, end of its last line, block node) for a top-level `key = { }`."""
    for n in parse_spans(text):
        if n.key == key and n.block:
            return _ls(text, n.kpos), _le(text, n.vend), n
    return None


def _nth(text, piece, pos):
    """How many times `piece` occurs in text before pos (so the same spot can be found again after edits)."""
    return text[:pos].count(piece)


def set_create_info(sid):
    """What the Create tab needs for set `sid`: its titles by tier with names and parents, and key prefixes."""
    m = model()
    if not collection_exists(sid):
        raise ValueError(f'unknown title set {sid}')
    members = sorted(collection_members(sid))
    eff = effect_dejure_edges()
    by = defaultdict(list)
    for t in members:
        if t not in m.titles:
            continue
        parent = next((p for p, _f, _l in eff.get(t, []) if p in members), None) or \
            next((v for _d, v, _f, _l in sorted(m.dejure.get(t, []), reverse=True) if v in members), None)
        by[t[0]].append({'key': t, 'name': m.name(t) or t, 'parent': parent})
    prefix = {}
    for tier_, lst in by.items():
        keys = [x['key'] for x in lst]
        p = os.path.commonprefix(keys)
        p = p[:p.rfind('_') + 1] if '_' in p[2:] else tier_ + '_'
        prefix[tier_] = p
    tiers = sorted(by, key=lambda k: TIER_ORDER.get(k, 0))
    top = tiers[-1] if tiers else None
    return {'set': sid, 'titles': by, 'prefix': prefix, 'tiers': tiers, 'top': top,
            'generator': sid in FRANKISH_GEN_SETS}


def expand_create(op):
    """{op: create_title, set, tier, like, parent, key, name, adj, color, capital, members} -> concrete edits."""
    m = model()
    sid, tier_, like, parent = op['set'], op['tier'], (op.get('like') or None), op['parent']
    key, name, adj = op['key'].strip(), op['name'].strip(), (op.get('adj') or op['name']).strip()
    members_in = [x for x in op.get('members', []) if x]
    if not collection_exists(sid):
        raise ValueError(f'unknown title set {sid}')
    if sid in FRANKISH_GEN_SETS:
        raise ValueError(f'set {sid} is built by tools/register_frankish_sets.py: add titles there, not here')
    setm = collection_members(sid)
    if tier_ not in ('d', 'k', 'e'):
        raise ValueError('only duchies, kingdoms and empires can be created here')
    if not re.match(r"^[dke]_[\w\-]+$", key) or key[0] != tier_:
        raise ValueError(f'key {key} must start with {tier_}_ and use letters, digits, _ or -')
    if key in m.titles:
        raise ValueError(f'{key} already exists ({m.titles[key].file})')
    if not name or '"' in name or '"' in adj:
        raise ValueError('give a name (no double quotes)')
    if parent not in setm or TIER_ORDER.get(parent[0], 0) <= TIER_ORDER[tier_]:
        raise ValueError(f'parent {parent} must be a higher-tier title of set {sid}')
    if like and (like not in setm or like[0] != tier_ or like not in m.titles):
        raise ValueError(f'{like} is not a {M.TIER_NAME[tier_]} of set {sid}')
    want = 'c' if tier_ == 'd' else ('d' if tier_ == 'k' else 'k')
    if not members_in:
        raise ValueError(f'pick the {M.TIER_NAME[want]} titles that go into {key}')
    for x in members_in:
        if x not in m.titles or x[0] != want:
            raise ValueError(f'{x} is not a {M.TIER_NAME[want]}')
        if want != 'c' and x not in setm:
            raise ValueError(f'{x} is not in set {sid}')
    col = op.get('color') or [128, 128, 128]
    col = [max(0, min(255, int(v))) for v in col[:3]]
    capital = op.get('capital') or ''
    if tier_ == 'd' and capital not in members_in:
        capital = members_in[0]
    if tier_ != 'd':
        first = m.titles.get(members_in[0])
        capital = capital or (first.capital if first and first.capital else '')
    today = dstr((6066, 1, 1))
    stamp = time.strftime('%Y-%m-%d')
    out, notes, warns = [], [], []
    eff = effect_dejure_edges()

    # 1. landed title: a copy of the sibling's block (keeps the set's gate), else a block built from the set's triggers
    tmpl_src = like or parent
    tf = m.titles[tmpl_src].file
    text = read_file(tf)['text']
    hit = _top_block(text, tmpl_src)
    if not hit:
        raise ValueError(f'{tmpl_src} is not a top-level block in {tf}')
    a, b, node = hit
    if like:
        blk = text[a:b]
        if any(c.key and c.block and M.TITLE_RE.match(c.key) for c in node.val):
            raise ValueError(f'{like} has titles nested inside it; pick a sibling without nested titles')
        first_line, rest = blk.split('\n', 1) if '\n' in blk else (blk, '')
        first_line = re.sub(rf"^(\s*){re.escape(like)}(\s*=\s*\{{).*$", rf"\g<1>{key}\g<2> # {name}", first_line)
        rest = re.sub(r"color\s*=\s*(?:rgb\s*|hsv\s*|hsv360\s*)?\{[^}]*\}", f"color = {{ {col[0]} {col[1]} {col[2]} }}", rest, count=1)
        if capital:
            rest = re.sub(r"capital\s*=\s*[\w\-']+", f"capital = {capital}", rest, count=1)
        new_blk = first_line + '\n' + rest
        if 'capital' not in new_blk and capital:
            new_blk = new_blk.replace('{', f'{{\n\tcapital = {capital}', 1)
    else:
        ssid = collection_source_set(sid) or sid
        nt, tt = f'LR_title_set_{ssid}_native_trigger', f'LR_title_set_{ssid}_creation_tooltip'
        ut = f'LR_title_set_{ssid}_unlocked_trigger'
        if nt not in m.scripted_triggers:
            raise ValueError(f'set {sid} has no {nt}; give a sibling title to copy')
        new_blk = (f"{key} = {{ # {name}\n\t# LR title set gate: also applies to usurping\n\tcan_create = {{\n"
                   f"\t\tcustom_tooltip = {{\n\t\t\ttext = {tt}\n\t\t\t{nt} = yes\n" +
                   (f"\t\t\t{ut} = yes\n" if ut in m.scripted_triggers else '') + "\t\t}\n\t}\n"
                   f"\tcolor = {{ {col[0]} {col[1]} {col[2]} }}\n" + (f"\tcapital = {capital}\n" if capital else '') +
                   "\n\tcan_be_named_after_dynasty = no\n\tai_primary_priority = { add = -1000 }\n}")
    anchor = text[a:b]
    out.append({'op': 'insert_after', 'date': today, 'file': tf, 'anchor': anchor, 'k': _nth(text, anchor, a),
                'text': '\n' + new_blk, 'note': f'{tf}: new landed title {key} ({name})'})

    # 2. membership: every list-like trigger the sibling is in (5+ `this = title:` lines), and Themes-style variables;
    #    without a sibling, the set's own title trigger next to the parent
    if like:
        for p in M._walk(MOD, 'common/scripted_triggers'):
            r = M.rel(p)
            ft = read_file(r)
            if not ft or _is_generated(ft['text']) or f'title:{like}' not in ft['text']:
                continue
            t2 = ft['text']
            for mm in re.finditer(rf"(?m)^[ \t]*this\s*=\s*title:{re.escape(like)}[ \t]*(#[^\n]*)?$", t2):
                # enclosing block must be a list (5+ entries)
                depth, i = 0, mm.start()
                while i > 0:
                    i -= 1
                    if t2[i] == '}':
                        depth += 1
                    elif t2[i] == '{':
                        if depth == 0:
                            break
                        depth -= 1
                j = t2.find('\n}', mm.end())
                seg = t2[i:mm.end() + 2000]
                if len(re.findall(r"this\s*=\s*title:", seg)) < 5:
                    continue
                line = mm.group(0)
                ind = line[:len(line) - len(line.lstrip())]
                out.append({'op': 'insert_after', 'date': today, 'file': r, 'anchor': line, 'k': _nth(t2, line, mm.start()),
                            'text': f"\n{ind}this = title:{key}", 'note': f'{r}: {key} listed like {like}'})
        # a small set (fewer than 5 titles, e.g. one just made by the set creator): its own title trigger is not a
        # "list" above, so add the new title next to the sibling there
        tname_ = f'LR_title_set_{collection_source_set(sid) or sid}_title_trigger'
        if tname_ in m.scripted_triggers:
            _n, r, _l = m.scripted_triggers[tname_]
            t2 = read_file(r)['text']
            hit_t = _top_block(t2, tname_)
            blk_t = t2[hit_t[0]:hit_t[1]] if hit_t else ''
            mm = re.search(rf"(?m)^[ \t]*this\s*=\s*title:{re.escape(like)}[ \t]*(#[^\n]*)?$", blk_t)
            if mm and not any(o.get('file') == r and o.get('anchor') == mm.group(0) for o in out):
                line = mm.group(0)
                ind = line[:len(line) - len(line.lstrip())]
                pos = hit_t[0] + mm.start()
                out.append({'op': 'insert_after', 'date': today, 'file': r, 'anchor': line, 'k': _nth(t2, line, pos),
                            'text': f"\n{ind}this = title:{key}", 'note': f'{r}: {key} added to {tname_} like {like}'})
        for p in M._walk(MOD, 'common/scripted_effects'):
            r = M.rel(p)
            ft = read_file(r)
            if not ft or _is_generated(ft['text']) or f'title:{like}' not in ft['text']:
                continue
            for mm in re.finditer(rf"(?m)^[ \t]*title:{re.escape(like)}\s*=\s*\{{\s*set_variable\s*=[^\n]*$", ft['text']):
                line = mm.group(0)
                out.append({'op': 'insert_after', 'date': today, 'file': r, 'anchor': line,
                            'k': _nth(ft['text'], line, mm.start()),
                            'text': '\n' + line.replace(f'title:{like}', f'title:{key}', 1),
                            'note': f'{r}: {key} tagged like {like}'})
    else:
        tname_ = f'LR_title_set_{collection_source_set(sid) or sid}_title_trigger'
        if tname_ not in m.scripted_triggers:
            raise ValueError(f'no {tname_}')
        _n, r, _l = m.scripted_triggers[tname_]
        t2 = read_file(r)['text']
        mm = re.search(rf"(?m)^[ \t]*this\s*=\s*title:{re.escape(parent)}[ \t]*(#[^\n]*)?$", t2)
        if not mm:
            raise ValueError(f'{parent} is not listed in {tname_}')
        line = mm.group(0)
        ind = line[:len(line) - len(line.lstrip())]
        hit_t = _top_block(t2, tname_)
        if hit_t and not any(c.key == 'OR' for c in hit_t[2].val):
            # a one-title trigger (a new set's top title): a second `this =` line would mean AND, so wrap both in OR
            blk_t = t2[hit_t[0]:hit_t[1]]
            out.append({'op': 'replace_in', 'date': today, 'file': r, 'anchor': blk_t, 'k': _nth(t2, blk_t, hit_t[0]),
                        'old': line, 'new': f"{ind}OR = {{\n{ind}\t{line.strip()}\n{ind}\tthis = title:{key}\n{ind}}}",
                        'note': f'{r}: {key} added to {tname_}'})
        else:
            out.append({'op': 'insert_after', 'date': today, 'file': r, 'anchor': line, 'k': _nth(t2, line, mm.start()),
                        'text': f"\n{ind}this = title:{key}", 'note': f'{r}: {key} added to {tname_}'})

    # 3. loc: name and adjective, next to the sibling's (or the parent's) loc
    src = m.loc_src.get(like or parent, '')
    if src.startswith('vanilla:') or not src:
        raise ValueError(f'no mod loc file for {like or parent}')
    lt = read_file(src)['text']
    lm = re.search(rf"(?m)^([ \t]*){re.escape(like or parent)}(:\d*)[ \t]*\"[^\n]*$", lt)
    if not lm:
        raise ValueError(f'{like or parent} not found in {src}')
    adj_m = re.search(rf"(?m)^[ \t]*{re.escape(like or parent)}_adj:\d*[ \t]*\"[^\n]*$", lt)
    anchor_l = adj_m.group(0) if adj_m else lm.group(0)
    apos = adj_m.start() if adj_m else lm.start()
    ind, num = lm.group(1), lm.group(2)
    out.append({'op': 'insert_after', 'date': today, 'file': src, 'anchor': anchor_l, 'k': _nth(lt, anchor_l, apos),
                'text': f'\n{ind}{key}{num} "{name}"\n{ind}{key}_adj{num} "{adj}"', 'note': f'{src}: loc for {key}'})

    # 4. layout
    hist_pattern = []   # (date) where the sibling is placed by history
    if like:
        hist_pattern = [d for d, v, _f, _l in sorted(m.dejure.get(like, [])) if v in setm]
    eff_places = []     # (file, line, anchor title) where the new title's own placement goes
    src_t = like or parent
    for P, f, l in eff.get(src_t, []):
        reaches = P in setm or any(pp in setm for pp, _f, _l in eff.get(P, []))
        if reaches and f != FRANKISH_GEN_FILE:
            eff_places.append((f, l))
    lay_eff = None   # a set made by the set creator: its layout places the first titles under the top title
    if not hist_pattern and not eff_places:
        lay = (_coll(sid) or {}).get('layout') or {}
        if lay.get('kind') == 'history' and lay.get('date'):
            hist_pattern = [pdate(lay['date'])]
        elif lay.get('kind') == 'effect' and lay.get('effect') and lay.get('file'):
            lay_eff = lay
        else:
            raise ValueError(f'{src_t} is not placed by history or a static effect, so the layout of {key} cannot be copied')
    blockfile = (m.hist_blocks.get(like) or [(None, 0)])[0][0] if like else None
    if not like and hist_pattern and not blockfile:
        # a set creator set placed by history: the parent's history file, else the set's own de jure file
        blockfile = (m.hist_blocks.get(parent) or [(None, 0)])[0][0] or \
            f'history/titles/Age 1 De Jure Base List/LR_title_set_{collection_source_set(sid) or sid}_dejure.txt'
    for d in hist_pattern:
        out.append({'op': 'set', 'title': key, 'date': dstr(d), 'field': 'de_jure_liege', 'value': parent,
                    'block_file': blockfile, 'new_title': True})
    new_lines = {}
    for f, l in eff_places:
        ft = read_file(f)
        t2 = ft['text']
        ls_ = [0] + [i + 1 for i, ch in enumerate(t2) if ch == '\n']
        at = ls_[l - 1]

        def find(nodes):
            for nd in nodes:
                if nd.block:
                    if nd.key == f'title:{src_t}' and nd.kpos <= at + 200 and nd.vend >= at:
                        return nd
                    r_ = find(nd.val)
                    if r_:
                        return r_
            return None
        nd = find(parse_spans(t2))
        if not nd:
            continue
        a2, b2 = _ls(t2, nd.kpos), _le(t2, nd.vend)
        anchor2 = t2[a2:b2]
        ind = t2[a2:nd.kpos]
        line_new = f"{ind}title:{key} = {{ set_de_jure_liege_title = title:{parent} }} # LR {stamp}: new {M.TIER_NAME[tier_]} (title history editor)"
        if not like:
            # anchored on the parent's own move: put it after the last title already placed under the parent there
            under = [(cl, c) for c, lst in eff.items() for p_, f_, cl in lst if p_ == parent and f_ == f]
            if under:
                cl, c = max(under)
                at2 = ls_[cl - 1]
                nd2 = None
                def find2(nodes):
                    for x in nodes:
                        if x.block:
                            if x.key == f'title:{c}' and x.kpos <= at2 + 200 and x.vend >= at2:
                                return x
                            r_ = find2(x.val)
                            if r_:
                                return r_
                    return None
                nd2 = find2(parse_spans(t2))
                if nd2:
                    a2, b2 = _ls(t2, nd2.kpos), _le(t2, nd2.vend)
                    anchor2 = t2[a2:b2]
        out.append({'op': 'insert_after', 'date': today, 'file': f, 'anchor': anchor2, 'k': _nth(t2, anchor2, a2),
                    'text': '\n' + line_new, 'note': f'{f}: {key} placed under {parent}'})
        new_lines[f] = line_new
    if lay_eff:
        f = lay_eff['file']
        line_new = f"\ttitle:{key} = {{ set_de_jure_liege_title = title:{parent} }} # LR {stamp}: new {M.TIER_NAME[tier_]} (title history editor)"
        ft = read_file(f)
        opener = f"{lay_eff['effect']} = {{"
        if ft and opener in ft['text']:
            t2 = ft['text']
            pos = t2.index(opener)
            anchor2 = t2[_ls(t2, pos):_le(t2, pos)]
            out.append({'op': 'insert_after', 'date': today, 'file': f, 'anchor': anchor2, 'k': _nth(t2, anchor2, _ls(t2, pos)),
                        'text': '\n' + line_new, 'note': f'{f}: {key} placed under {parent}'})
        elif ft:
            raise ValueError(f'{f} has no {lay_eff["effect"]}')
        else:
            out.append({'op': 'write_whole', 'date': today, 'file': f,
                        'text': (f"# LR title set {sid}: its switchable de jure layout, made by the title history editor, {stamp}.\n"
                                 "# Run it from a decision or event to put the set's titles and counties in place; the editor's\n"
                                 "# Create tab adds a line here for every new title.\n"
                                 f"{opener}\n{line_new}\n}}\n"),
                        'note': f'{f}: {lay_eff["effect"]} (new file), {key} placed under {parent}'})
        new_lines[f] = line_new

    # members into the new title (in the order given, each after the previous one)
    last_line = {}
    for x in members_in:
        moved = False
        for P, f, l in eff.get(x, []):
            reaches = P in setm or any(pp in setm for pp, _f, _l in eff.get(P, []))
            if not reaches or f not in new_lines:
                continue
            ft = read_file(f)
            line = ft['text'].split('\n')[l - 1]
            if f'title:{P}' not in line:
                continue
            pos = sum(len(z) + 1 for z in ft['text'].split('\n')[:l - 1])
            out.append({'op': 'replace_in', 'date': today, 'file': f, 'anchor': line, 'k': _nth(ft['text'], line, pos),
                        'old': f'title:{P}', 'new': f'title:{key}', 'note': f'{f}: {x} moves from {P} to {key}'})
            moved = True
        for f, line_new in new_lines.items():
            if any(f_ == f for P_, f_, _l in eff.get(x, []) if P_ in setm or any(pp in setm for pp, _a, _b in eff.get(P_, []))):
                continue
            ind = line_new[:len(line_new) - len(line_new.lstrip())]
            mline = f"{ind}title:{x} = {{ set_de_jure_liege_title = title:{key} }}"
            out.append({'op': 'insert_after', 'date': today, 'file': f, 'anchor': last_line.get(f, line_new), 'k': 0,
                        'text': '\n' + mline, 'note': f'{f}: {x} into {key}', 'after_new': True})
            last_line[f] = mline
            moved = True
        for d in hist_pattern:
            out.append({'op': 'set', 'title': x, 'date': dstr(d), 'field': 'de_jure_liege', 'value': key, 'new_parent': True})
            moved = True
        if not moved:
            warns.append(f'{x}: no placement found to move into {key}')
    notes.insert(0, f'new {M.TIER_NAME[tier_]} {key} "{name}" in set {sid} under {parent}'
                    f'{" like " + like if like else " (no sibling: built from the set triggers)"}, '
                    f'with {len(members_in)} {M.TIER_NAME[want]} title(s); capital {capital or "-"}')
    for g in TSM_GENS:
        out.append({'op': 'gen_run', 'date': today, 'run': g})
    return out, notes, warns



# ---------------------------------------------------------------- title collections: sets, groups, layers; era / group / lineage
# The registry (title_set_registry.json) is the editor's source of truth for how title collections are classified.
# Saving it from the Sets tab also writes common/scripted_triggers/LR_title_classification_triggers.txt and a table in
# LR_title_set_rules.md. In the mod, the older LR_title_group_*_trigger groups are really eras; the new "groups" of
# sets get LR_title_set_group_*_trigger to keep the names apart.
REGISTRY = os.path.join(HERE, 'title_set_registry.json')
CLASS_TRIGGERS = 'common/scripted_triggers/LR_title_classification_triggers.txt'
RULES_DOC = '@root/LR_title_set_rules.md'
DOC_START, DOC_END = '<!-- title classification: generated by the title history editor -->', '<!-- end of title classification -->'

DEFAULT_REGISTRY = {
    'eras': [
        {'id': 'base', 'name': 'Base', 'date': '100.1.1', 'prime': 'base_list'},
        {'id': 'bronze', 'name': 'Bronze Age', 'date': '1700.1.1', 'prime': 'bronze'},
        {'id': 'classical', 'name': 'Classical', 'date': '3800.1.1', 'prime': 'classical'},
        {'id': 'hellenistic', 'name': 'Hellenistic', 'date': '4677.1.1', 'prime': 'hellenistic'},
        {'id': 'early_antiquity', 'name': 'Early Antiquity', 'date': '4974.1.1', 'prime': 'roman_provincia'},
        {'id': 'late_antiquity', 'name': 'Late Antiquity', 'date': '5286.1.1', 'prime': 'roman_diocese'},
        {'id': 'medieval', 'name': 'Medieval', 'date': '5476.1.1', 'prime': 'medieval'},
        {'id': 'warlord', 'name': 'Warlord', 'date': '5936.1.1', 'prime': 'warlord'},
    ],
    'groups': {'roman_world': 'Roman world (West and East)', 'frankish': 'Frankish world', 'celtic': 'Celtic',
               'near_east': 'Near East'},
    'lineages': {'roman': 'Roman: provincia, diocese, themata'},
    'collections': {
        'base_list': {'name': 'Base list', 'source': 'group', 'era': 'base'},
        'bronze': {'name': 'Bronze Age', 'source': 'group', 'era': 'bronze'},
        'hebrew': {'name': 'Hebrew', 'source': 'set', 'era': 'bronze', 'group': 'near_east'},
        'classical': {'name': 'Classical', 'source': 'group', 'era': 'classical'},
        'persian': {'name': 'Persian satrapies', 'source': 'set', 'era': 'classical', 'group': 'near_east'},
        'hellenistic': {'name': 'Hellenistic', 'source': 'set', 'era': 'hellenistic'},
        'roman': {'name': 'Roman (whole set)', 'source': 'set', 'group': 'roman_world'},
        'roman_provincia': {'name': 'Roman provinciae', 'source': 'set', 'set': 'roman', 'prefixes': ['k_provincia_'],
                            'era': 'early_antiquity', 'group': 'roman_world', 'lineage': 'roman', 'stage': 1},
        'roman_diocese': {'name': 'Roman dioceses', 'source': 'set', 'set': 'roman',
                          'prefixes': ['d_roman_province_', 'k_diocese_', 'e_praetorian_'],
                          'era': 'late_antiquity', 'group': 'roman_world', 'lineage': 'roman', 'stage': 2},
        'medieval': {'name': 'Medieval', 'source': 'group', 'era': 'medieval'},
        'themes': {'name': 'Themata', 'source': 'set', 'era': 'medieval', 'group': 'roman_world', 'lineage': 'roman',
                   'stage': 3},
        'frankish': {'name': 'Frankish regna', 'source': 'set', 'era': 'medieval', 'group': 'frankish'},
        'german': {'name': 'German regna', 'source': 'set', 'era': 'medieval', 'group': 'frankish'},
        'missatica': {'name': 'Missatica', 'source': 'set', 'era': 'medieval', 'group': 'frankish'},
        'brythonic': {'name': 'Brythonic', 'source': 'set', 'era': 'medieval', 'group': 'celtic'},
        'galatian': {'name': 'Galatian', 'source': 'set', 'era': 'medieval', 'group': 'celtic'},
        'punic': {'name': 'Punic', 'source': 'set', 'era': 'medieval', 'group': 'near_east'},
        'warlord': {'name': 'Warlord', 'source': 'group', 'era': 'warlord'},
    },
}


def registry():
    try:
        r = json.load(open(REGISTRY, encoding='utf-8'))
        if isinstance(r, dict) and r.get('collections'):
            return r
    except (OSError, ValueError):
        pass
    return json.loads(json.dumps(DEFAULT_REGISTRY))


def _coll(cid, reg=None):
    reg = reg or registry()
    c = reg['collections'].get(cid)
    if c:
        return c
    m = model()
    if cid in m.sets:      # a set the registry does not list yet
        return {'name': cid, 'source': 'set'}
    if cid in m.groups:
        return {'name': cid, 'source': 'group'}
    return None


def collection_exists(cid):
    return _coll(cid) is not None


def collection_source_set(cid):
    """The mod title set behind a collection (for set triggers), or None for history groups."""
    c = _coll(cid)
    if not c or c.get('source') != 'set':
        return None
    return c.get('set', cid)


def collection_members(cid, reg=None):
    """A collection's titles: a set or history group, narrowed by key prefixes and/or to the titles under given top
    titles (`under`, at the collection's era date; the top titles themselves count too)."""
    m = model()
    reg = reg or registry()
    c = _coll(cid, reg)
    if not c:
        raise ValueError(f'unknown title collection {cid}')
    src = c.get('set', cid)
    if c.get('source') == 'group':
        base = set(m.groups.get(c.get('group', cid), ()))
    else:
        base = set(m.sets[src]['titles']) if src in m.sets else set()
    pf = c.get('prefixes')
    if pf:
        base = {t for t in base if t.startswith(tuple(pf))}
    under = c.get('under')
    if under:
        era = next((e for e in reg['eras'] if e['id'] == c.get('era')), None)
        d = pdate(c.get('date') or (era or {}).get('date') or '6066.1.1')
        tops = set(under)
        base = {t for t in base if t in tops or any(x in tops for x, _s in m.chain_at(t, d))}
        base |= {u for u in under if u in m.titles}
    return base


def collection_list():
    """Every collection for the menus, ordered by era (prime first), with its classification."""
    m = model()
    reg = registry()
    eras = reg['eras']
    era_ix = {e['id']: i for i, e in enumerate(eras)}
    prime = {e['prime']: e['id'] for e in eras if e.get('prime')}
    seen = set(reg['collections'])
    colls = dict(reg['collections'])
    for s in m.sets:
        if s not in seen:
            colls[s] = {'name': s, 'source': 'set'}
    out = []
    for cid, c in colls.items():
        try:
            mem = collection_members(cid)
        except (ValueError, KeyError):
            mem = set()
        out.append({'id': cid, 'name': c.get('name', cid), 'source': c.get('source'), 'set': collection_source_set(cid),
                    'era': c.get('era'), 'group': c.get('group'), 'lineage': c.get('lineage'), 'stage': c.get('stage'),
                    'prefixes': c.get('prefixes'), 'under': c.get('under'), 'future': bool(c.get('future')),
                    'zones': c.get('zones') or {}, 'prime': prime.get(cid) == c.get('era') and cid in prime,
                    'n': len(mem), 'tiers': dict(Counter(t[0] for t in mem)),
                    'generator': cid in FRANKISH_GEN_SETS})
    out.sort(key=lambda x: (era_ix.get(x['era'], 99), not x['prime'], x['name'].lower()))
    return {'collections': out, 'eras': eras, 'groups': reg.get('groups', {}), 'lineages': reg.get('lineages', {})}


def _membership_lines(cid, ind, reg=None):
    c = _coll(cid, reg)
    if c.get('prefixes') or c.get('under'):
        return [f'{ind}this = title:{t}' for t in sorted(collection_members(cid, reg))]
    if c.get('source') == 'group':
        return [f"{ind}LR_title_group_{c.get('group', cid)}_trigger = yes"]
    return [f"{ind}LR_title_set_{c.get('set', cid)}_title_trigger = yes"]


def classification_triggers(reg, pending=()):
    """The generated trigger file for a registry. `pending`: set title triggers written in the same plan (set creator)."""
    m = model()
    lines = ['﻿# GENERATED by title_history_editor (Sets tab) from title_history_editor/title_set_registry.json - do not edit',
             '# by hand: change the registry in the editor and save. Title scope.',
             '# LR_title_era_<era>_trigger: the title belongs to a collection of that era.',
             '# LR_title_set_group_<group>_trigger: ... to a collection of that group of sets (LR_title_group_* are the',
             '#   older de jure groups, which are eras).',
             '# LR_title_lineage_<lineage>_trigger and LR_title_lineage_<lineage>_stage_<n>_trigger: ... to a lineage (stage).', '']
    problems = []

    def block(name, cids, comment):
        cids = [c for c in cids if _coll(c, reg)]
        body = []
        for cid in cids:
            c = _coll(cid, reg)
            if not c.get('prefixes') and not c.get('under'):
                tn = (f"LR_title_group_{c.get('group', cid)}_trigger" if c.get('source') == 'group'
                      else f"LR_title_set_{c.get('set', cid)}_title_trigger")
                if tn not in m.scripted_triggers and tn not in pending:
                    problems.append(f'{cid}: {tn} does not exist')
                    continue
            body += _membership_lines(cid, '\t\t', reg)
        if not body:
            return
        lines.append(f'# {comment}')
        lines.append(f'{name} = {{')
        if len(body) == 1:
            lines.append(body[0][1:])          # one item: no OR (tiger: "OR with only one item")
        else:
            lines.append('\tOR = {')
            lines.extend(body)
            lines.append('\t}')
        lines.append('}')
        lines.append('')

    colls = reg['collections']
    for e in reg['eras']:
        block(f"LR_title_era_{e['id']}_trigger", [c for c, v in colls.items() if v.get('era') == e['id']],
              f"era {e['name']} ({e.get('date', '')}), prime: {e.get('prime', '-')}")
    for g, gname in reg.get('groups', {}).items():
        block(f'LR_title_set_group_{g}_trigger', [c for c, v in colls.items() if v.get('group') == g], f'group {gname}')
    for ln, lname in reg.get('lineages', {}).items():
        members = sorted([(v.get('stage') or 0, c) for c, v in colls.items() if v.get('lineage') == ln])
        block(f'LR_title_lineage_{ln}_trigger', [c for _s, c in members], f'lineage {lname}')
        for st_, c in members:
            if st_:
                block(f'LR_title_lineage_{ln}_stage_{st_}_trigger', [c], f'lineage {lname}, stage {st_}: {colls[c].get("name", c)}')
    # zones: homeland, height of power, hypothetical (province scope, from geographical regions)
    regs = geo_regions()
    zone_lines = []
    for cid, c in colls.items():
        for z in ZONES:
            names = (c.get('zones') or {}).get(z) or []
            if not names:
                continue
            bad = [n for n in names if n not in regs]
            if bad:
                problems.append(f'{cid} {z}: no geographical region {", ".join(bad)}')
                continue
            zone_lines.append(f"# {c.get('name', cid)}: {ZONE_NAMES[z].lower()} (province scope)")
            zone_lines.append(f'LR_title_zone_{cid}_{z}_trigger = {{')
            if len(names) == 1:
                zone_lines.append(f'\tgeographical_region = {names[0]}')
            else:
                zone_lines.append('\tOR = {')
                zone_lines += [f'\t\tgeographical_region = {n}' for n in names]
                zone_lines.append('\t}')
            zone_lines += ['}', '']
    if zone_lines:
        lines += ['# Zones of the collections: LR_title_zone_<collection>_<homeland|height|hypothetical>_trigger (province', '#   scope): homeland, the height of its power, and hypothetical lands it never held.', ''] + zone_lines
    return '\n'.join(lines) + '\n', problems


ZONES = ('homeland', 'height', 'hypothetical')
ZONE_NAMES = {'homeland': 'Homeland', 'height': 'Height of power', 'hypothetical': 'Hypothetical'}


def zone_counties(cid, reg=None):
    """zone -> counties (from the collection's geographical regions)."""
    c = _coll(cid, reg) or {}
    out = {}
    for z in ZONES:
        names = (c.get('zones') or {}).get(z) or []
        s = set()
        for n in names:
            try:
                s |= geo_counties(n)
            except ValueError:
                pass
        out[z] = s
    return out


def classification_doc(reg):
    eras = {e['id']: e for e in reg['eras']}
    rows = ['## Title classification', '',
            'Generated by the title history editor (Sets tab) from `title_history_editor/title_set_registry.json`; '
            'triggers in `common/scripted_triggers/LR_title_classification_triggers.txt`. '
            'Era = when a layout belongs (each era has a prime collection); group = sets that belong together; '
            'lineage = successive layouts of one polity.', '',
            '| Collection | Source | Era | Group | Lineage |', '|---|---|---|---|---|']
    for e in reg['eras']:
        for cid, c in reg['collections'].items():
            if c.get('era') != e['id']:
                continue
            src = (f"group `{c.get('group', cid)}`" if c.get('source') == 'group' else f"set `{c.get('set', cid)}`") + \
                  (f" ({', '.join('`' + p + '*`' for p in c['prefixes'])})" if c.get('prefixes') else '')
            era = e['name'] + (' (prime)' if e.get('prime') == cid else '') + (f" ({c['date']})" if c.get('date') else '')
            grp = reg.get('groups', {}).get(c.get('group'), '') if c.get('group') else ''
            lin = (reg.get('lineages', {}).get(c.get('lineage'), c.get('lineage', '')) +
                   (f", stage {c['stage']}" if c.get('stage') else '')) if c.get('lineage') else ''
            rows.append(f"| {c.get('name', cid)} (`{cid}`) | {src} | {era} | {grp} | {lin} |")
    zrows = []
    for cid, c in reg['collections'].items():
        zs = c.get('zones') or {}
        if any(zs.get(z) for z in ZONES) or c.get('future'):
            zrows.append(f"| {c.get('name', cid)}{' (future)' if c.get('future') else ''} | " +
                         ' | '.join(', '.join(f'`{n}`' for n in (zs.get(z) or [])) for z in ZONES) + ' |')
    loose = [cid for cid, c in reg['collections'].items() if c.get('era') not in eras]
    for cid in loose:
        rows.append(f"| {reg['collections'][cid].get('name', cid)} (`{cid}`) | | (no era) | | |")
    if zrows:
        rows += ['', '### Zones', '', 'Homeland, height of power and hypothetical lands, as geographical regions '
                 '(`LR_title_zone_<collection>_<zone>_trigger`, province scope).', '',
                 '| Collection | Homeland | Height of power | Hypothetical |', '|---|---|---|---|'] + zrows
    return DOC_START + '\n' + '\n'.join(rows) + '\n' + DOC_END


def expand_registry_save(op):
    reg = op['registry']
    for k in ('eras', 'collections'):
        if k not in reg:
            raise ValueError(f'registry has no {k}')
    ids = re.compile(r'^[a-z0-9_]+$')
    for e in reg['eras']:
        if not ids.match(e.get('id', '')):
            raise ValueError(f"era id {e.get('id')!r}: use a-z, 0-9 and _")
    for g in list(reg.get('groups', {})) + list(reg.get('lineages', {})):
        if not ids.match(g):
            raise ValueError(f'group/lineage id {g!r}: use a-z, 0-9 and _')
    for cid, c in reg['collections'].items():
        if not ids.match(cid):
            raise ValueError(f'collection id {cid!r}: use a-z, 0-9 and _')
        if c.get('source') not in ('set', 'group'):
            raise ValueError(f'{cid}: source must be set or group')
    for cid, c in reg['collections'].items():
        for u in c.get('under') or []:
            if not KEY_RE.match(u):
                raise ValueError(f'{cid}: bad title {u!r} in under')
    return _registry_writes(reg), [f'registry: {len(reg["collections"])} collections, {len(reg["eras"])} eras, '
                                   f'{len(reg.get("groups", {}))} groups, {len(reg.get("lineages", {}))} lineages'], []


def _registry_writes(reg, pending=()):
    """write_whole ops for the registry, the generated classification triggers and the rules doc table."""
    trig, problems = classification_triggers(reg, pending)
    if problems:
        raise ValueError('; '.join(problems))
    out = [{'op': 'write_whole', 'date': '6066.1.1', 'file': '@editor/title_set_registry.json',
            'text': json.dumps(reg, ensure_ascii=False, indent=1) + '\n', 'note': 'title_set_registry.json'},
           {'op': 'write_whole', 'date': '6066.1.1', 'file': CLASS_TRIGGERS, 'text': trig.lstrip('﻿'),
            'note': f'{CLASS_TRIGGERS} (generated)'}]
    doc = read_file(RULES_DOC)
    if doc:
        t = doc['text']
        new = classification_doc(reg)
        if DOC_START in t and DOC_END in t:
            a, b = t.index(DOC_START), t.index(DOC_END) + len(DOC_END)
            t2 = t[:a] + new + t[b:]
        else:
            t2 = t.rstrip('\n') + '\n\n' + new + '\n'
        out.append({'op': 'write_whole', 'date': '6066.1.1', 'file': RULES_DOC, 'text': t2, 'note': 'LR_title_set_rules.md: classification table'})
    return out


# ---------------------------------------------------------------- set creator: a new title set in the mod
# The mod side of a title set (see the Punic and Pontic sets): LR_title_set_<id>_title_trigger (its titles),
# _native_trigger (who may use it), _outsider_trigger, optional _unlocked_trigger (a global variable), a line in
# LR_is_set_title_trigger and LR_may_use_title_set_trigger (LR_title_set_triggers.txt), a creation gate in
# LR_title_creation_rules_trigger, the gate's tooltip, a top title (new, or existing titles), and a registry entry.
# The registry entry also records the set's layout (history at a date, or a switchable scripted effect), which the
# Create tab uses to place the set's first titles under the top title.
SET_TRIGGERS = 'common/scripted_triggers/LR_title_set_triggers.txt'
CREATION_RULES = 'common/scripted_triggers/LR_title_creation_rules_triggers.txt'
VANILLA = M.GAME   # LR 2026-12-05: found by title_set_app/model.py (the game moved to D:)
NATIVE_KINDS = ('any', 'heritage', 'culture', 'faith', 'religion')
_native_cache = None


def native_options():
    """Keys for the set creator's 'who may use it' lists: heritages, cultures, faiths and religions (mod + vanilla)."""
    global _native_cache
    if _native_cache:
        return _native_cache
    out = {'heritage': set(), 'culture': set(), 'faith': set(), 'religion': set()}

    def scan(root):
        for sub, kind in (('common/culture/pillars', 'pillar'), ('common/culture/cultures', 'culture'),
                          ('common/religion/religion_types', 'religion'), ('common/religion/faith_types', 'faith')):
            d = os.path.join(root, sub)
            if not os.path.isdir(d):
                continue
            for fn in os.listdir(d):
                if not fn.endswith('.txt'):
                    continue
                try:
                    text = open(os.path.join(d, fn), encoding='utf-8-sig', errors='replace').read()
                except OSError:
                    continue
                for nd in parse_spans(text):
                    if not (nd.key and nd.block) or nd.key.startswith('@'):
                        continue
                    if kind == 'pillar':
                        if nd.key.startswith('heritage_'):
                            out['heritage'].add(nd.key)
                    else:   # 1.21: religions and faiths are separate database types, each key at the top level
                        out[kind].add(nd.key)
    scan(VANILLA)
    scan(MOD)
    _native_cache = {k: sorted(v) for k, v in out.items()}
    return _native_cache


def _append_in_block(rel, key, inner, new_text, note, today):
    """insert_after op: new_text after the last item of top-level block `key` (or of its child block `inner`)."""
    ft = read_file(rel)
    if not ft:
        raise ValueError(f'{rel} not found')
    t = ft['text']
    hit = _top_block(t, key)
    if not hit:
        raise ValueError(f'{key} not found in {rel}')
    node = hit[2]
    if inner:
        node = next((c for c in node.val if c.key == inner and c.block), None)
        if not node:
            raise ValueError(f'{key} in {rel} has no {inner} block')
    items = [c for c in node.val if c.key]
    if not items:
        raise ValueError(f'{key} in {rel} is empty')
    last = items[-1]
    a = _ls(t, last.kpos)
    anchor = t[a:_le(t, last.vend)]
    ind = t[a:last.kpos]
    body = '\n'.join(ind + ln if ln else ln for ln in new_text.split('\n'))
    return {'op': 'insert_after', 'date': today, 'file': rel, 'anchor': anchor, 'k': _nth(t, anchor, a),
            'text': '\n' + body, 'note': note}


def expand_set_create(op):
    """{op: set_create, id, name, era, group, group_name, lineage, stage, admin, native: {kind, keys}, tooltip, unlock,
    top: {mode: new|existing, tier, key, name, adj, color, capital | keys}, layout: {kind: history|effect, date}}."""
    m = model()
    reg = registry()
    sid = (op.get('id') or '').strip()
    today = dstr((6066, 1, 1))
    stamp = time.strftime('%Y-%m-%d')
    notes, warns, out = [], [], []
    if not re.match(r'^[a-z][a-z0-9_]*$', sid):
        raise ValueError('set id: start with a letter; use a-z, 0-9 and _')
    if sid in reg['collections'] or sid in m.sets or f'LR_title_set_{sid}_title_trigger' in m.scripted_triggers:
        raise ValueError(f'a title set or collection {sid} already exists')
    name = (op.get('name') or '').strip()
    if not name or '"' in name:
        raise ValueError('give the set a name (no double quotes)')
    era = op.get('era') or ''
    if era and not any(e['id'] == era for e in reg['eras']):
        raise ValueError(f'unknown era {era}')
    group, gname = (op.get('group') or '').strip(), (op.get('group_name') or '').strip()
    if group and not re.match(r'^[a-z0-9_]+$', group):
        raise ValueError('group id: use a-z, 0-9 and _')
    lineage = (op.get('lineage') or '').strip()
    if lineage and lineage not in reg.get('lineages', {}):
        raise ValueError(f'unknown lineage {lineage}')
    # who may use it
    nat = op.get('native') or {'kind': 'any'}
    kind = nat.get('kind') or 'any'
    if kind not in NATIVE_KINDS:
        raise ValueError(f'native kind must be one of {", ".join(NATIVE_KINDS)}')
    keys = [k for k in (nat.get('keys') or []) if k]
    if kind != 'any':
        if not keys:
            raise ValueError(f'pick at least one {kind}')
        known = native_options()[kind]
        bad = [k for k in keys if k not in known]
        if bad:
            raise ValueError(f'no {kind} {", ".join(bad)} in the mod or the game')
    tip = (op.get('tooltip') or '').strip() or f'Only rulers entitled to the {name} may create its titles'
    if '"' in tip:
        raise ValueError('tooltip: no double quotes')
    unlock = (op.get('unlock') or '').strip()
    if unlock and not re.match(r'^[A-Za-z_][\w]*$', unlock):
        raise ValueError('unlock: a global variable name (letters, digits, _)')
    # top title(s)
    top = op.get('top') or {}
    new_top = None
    if top.get('mode') == 'existing':
        tops = [k.strip() for k in top.get('keys') or [] if k.strip()]
        if not tops:
            raise ValueError('give the existing top title(s)')
        for k in tops:
            if k not in m.titles:
                raise ValueError(f'{k} is not a landed title')
            if k[0] == 'c' or k[0] == 'b':
                raise ValueError(f'{k}: a top title must be a duchy or higher')
            others = [s for s, d in m.sets.items() if k in d['titles']]
            if others:
                warns.append(f'{k} is already in set {", ".join(others)}; it will be in both')
    else:
        tier_ = top.get('tier') or 'e'
        key = (top.get('key') or '').strip()
        tname = (top.get('name') or '').strip()
        tadj = (top.get('adj') or tname).strip()
        if tier_ not in ('h', 'e', 'k', 'd'):
            raise ValueError('top tier must be h, e, k or d')
        if not re.match(rf'^{tier_}_[\w\-]+$', key):
            raise ValueError(f'top title key must start with {tier_}_')
        if key in m.titles:
            raise ValueError(f'{key} already exists ({m.titles[key].file})')
        if not tname or '"' in tname or '"' in tadj:
            raise ValueError('give the top title a name (no double quotes)')
        cap = (top.get('capital') or '').strip()
        if cap and (cap not in m.titles or cap[0] != 'c'):
            raise ValueError(f'capital {cap} is not a county')
        col = [max(0, min(255, int(v))) for v in (top.get('color') or [128, 128, 128])[:3]]
        new_top = {'tier': tier_, 'key': key, 'name': tname, 'adj': tadj, 'capital': cap, 'color': col}
        tops = [key]
    lay = op.get('layout') or {}
    if lay.get('kind') not in ('history', 'effect'):
        raise ValueError('layout: history or effect')
    layout = {'kind': lay['kind']}
    if lay['kind'] == 'history':
        d = lay.get('date') or next((e.get('date') for e in reg['eras'] if e['id'] == era), '') or ''
        if not DATE_RE.match(d):
            raise ValueError('layout date: Y.M.D (LR years), e.g. 4682.12.4')
        layout['date'] = d
    else:
        layout['effect'] = f'LR_title_set_{sid}_layout_effect'
        layout['file'] = f'common/scripted_effects/LR_title_set_{sid}_layout_effects.txt'

    T = f'LR_title_set_{sid}'
    trig_file = f'common/scripted_triggers/LR_title_set_{sid}_triggers.txt'
    loc_file = f'localization/english/titles/LR_{sid}_title_set_l_english.yml'
    lt_file = f'common/landed_titles/02_LR_{sid}_title_set.txt'
    for rel in (trig_file, loc_file) + ((lt_file,) if new_top else ()):
        if read_file(rel):
            raise ValueError(f'{rel} already exists')

    # 1. the set's own triggers (new file)
    if kind == 'any':
        native_body = '\talways = yes'
        native_what = 'anyone'
    else:
        tests = {'heritage': lambda k: f'culture ?= {{ has_cultural_pillar = {k} }}',
                 'culture': lambda k: f'culture ?= culture:{k}',
                 'faith': lambda k: f'faith ?= faith:{k}',
                 'religion': lambda k: f'faith.religion = religion:{k}'}[kind]
        native_what = f'{kind} ' + ', '.join(keys)
        native_body = '\t' + tests(keys[0]) if len(keys) == 1 else \
            '\tOR = {\n' + '\n'.join('\t\t' + tests(k) for k in keys) + '\n\t}'
    if len(tops) == 1:
        title_body = f'\tthis = title:{tops[0]}'
    else:
        title_body = '\tOR = {\n' + '\n'.join(f'\t\tthis = title:{k}' for k in tops) + '\n\t}'
    tl = [f'# LR title set "{name}" ({sid}): made by the title history editor (set creator), {stamp}.',
          '# The Create tab adds the set\'s titles to the title trigger.', '',
          f'# Title: one of the {name} set\'s titles', f'{T}_title_trigger = {{', title_body, '}', '',
          f'# Character: may use the {name} set ({native_what})', f'{T}_native_trigger = {{', native_body, '}', '',
          f'# Character: holds a {name} set title without being native to the set', f'{T}_outsider_trigger = {{',
          f'\tNOT = {{ {T}_native_trigger = yes }}', f'\tany_held_title = {{ {T}_title_trigger = yes }}', '}', '']
    if unlock:
        tl += [f'# The {name} set is unlocked (global variable {unlock}, set by a decision or event)',
               f'{T}_unlocked_trigger = {{', f'\thas_global_variable = {unlock}', '}', '']
    out.append({'op': 'write_whole', 'date': today, 'file': trig_file, 'text': '\n'.join(tl),
                'note': f'{trig_file}: the {name} set triggers (new file)'})

    # 2. the shared set triggers and the creation gate
    out.append(_append_in_block(SET_TRIGGERS, 'LR_is_set_title_trigger', 'OR', f'{T}_title_trigger = yes',
                                f'{SET_TRIGGERS}: {sid} in LR_is_set_title_trigger', today))
    out.append(_append_in_block(SET_TRIGGERS, 'LR_may_use_title_set_trigger', None,
                                f'trigger_if = {{\n\tlimit = {{ $TITLE$ = {{ {T}_title_trigger = yes }} }}\n\t{T}_native_trigger = yes\n}}',
                                f'{SET_TRIGGERS}: {sid} in LR_may_use_title_set_trigger', today))
    gate = [f'trigger_if = {{', f'\tlimit = {{ $TITLE$ = {{ {T}_title_trigger = yes }} }}', '\tcustom_tooltip = {',
            f'\t\ttext = {T}_creation_tooltip', f'\t\t{T}_native_trigger = yes']
    if unlock:
        gate.append(f'\t\t{T}_unlocked_trigger = yes')
    gate += ['\t}', '}']
    out.append(_append_in_block(CREATION_RULES, 'LR_title_creation_rules_trigger', None, '\n'.join(gate),
                                f'{CREATION_RULES}: creation gate for the {name} set', today))

    # 3. loc (new file)
    ll = ['l_english:', f' # LR title set "{name}" ({sid}): made by the title history editor (set creator), {stamp}',
          f' {T}_creation_tooltip: "{tip}"']
    if new_top:
        ll += [f' {new_top["key"]}: "{new_top["name"]}"', f' {new_top["key"]}_adj: "{new_top["adj"]}"']
    out.append({'op': 'write_whole', 'date': today, 'file': loc_file, 'text': '\n'.join(ll) + '\n',
                'note': f'{loc_file}: loc (new file)'})

    # 4. the new top title (new file); it holds no land until the Create tab puts titles under it
    if new_top:
        c = new_top['color']
        gate_lines = [f'\t\t\t{T}_native_trigger = yes'] + ([f'\t\t\t{T}_unlocked_trigger = yes'] if unlock else [])
        blk = [f'# LR title set "{name}" ({sid}): made by the title history editor (set creator), {stamp}', '',
               f'{new_top["key"]} = {{ # {new_top["name"]}', f'\t# LR title set gate ({sid}): also applies to usurping',
               '\tcan_create = {', '\t\tcustom_tooltip = {', f'\t\t\ttext = {T}_creation_tooltip'] + gate_lines + \
              ['\t\t}', '\t}', f'\tcolor = {{ {c[0]} {c[1]} {c[2]} }}'] + \
              ([f'\tcapital = {new_top["capital"]}'] if new_top['capital'] else []) + \
              (['\tcan_be_named_after_dynasty = no'] if op.get('admin') else []) + \
              ['\tignore_titularity_for_title_weighting = yes', '}', '']
        out.append({'op': 'write_whole', 'date': today, 'file': lt_file, 'text': '\n'.join(blk),
                    'note': f'{lt_file}: top title {new_top["key"]} "{new_top["name"]}" (new file)'})

    # 5. registry entry (and the generated classification triggers)
    reg2 = json.loads(json.dumps(reg))
    if group and group not in reg2.setdefault('groups', {}):
        reg2['groups'][group] = gname or group
    entry = {'name': name, 'source': 'set'}
    if era:
        entry['era'] = era
    if group:
        entry['group'] = group
    if lineage:
        entry['lineage'] = lineage
        if op.get('stage'):
            entry['stage'] = int(op['stage'])
    if op.get('admin'):
        entry['admin'] = True
    entry['layout'] = layout
    entry['created'] = stamp
    reg2['collections'][sid] = entry
    out += _registry_writes(reg2, pending={f'{T}_title_trigger'})

    notes.insert(0, f'new title set {sid} "{name}"' + (f' ({era} era' if era else ' (no era') +
                 (f', group {group}' if group else '') + (f', lineage {lineage}' if lineage else '') + ')' +
                 f'; top {", ".join(tops)}; may use: {native_what}' + (f'; unlocked by global variable {unlock}' if unlock else '') +
                 f'; layout: {"history at " + layout["date"] if layout["kind"] == "history" else "switchable effect " + layout["effect"]}')
    warns.append('not on the Title Set Map yet: add it to tools/gen_title_set_map.py and gen_title_set_preview.py when it has titles')
    if new_top:
        warns.append(f'{new_top["key"]} holds no land yet: use the Create tab (set {sid}) to add titles under it')
    return out, notes, warns


# ---------------------------------------------------------------- checks
@pinned
def base_check(date=(100, 1, 1)):
    """Every county on the map must sit in the base set at 100.1.1 (the Primordial era): its de jure duchy, and every title above it,
    base-list titles. Landless counties (no province, e.g. the merchant-family counties) are counted, not flagged."""
    m = model()
    base = collection_members('base_list')
    on_map = set(m.province_county.values())
    bad, landless = [], 0
    for k, t in m.titles.items():
        if t.tier != 'c':
            continue
        if k not in on_map:
            landless += 1
            continue
        ch = [x for x, _s in m.chain_at(k, date)]
        if not ch:
            bad.append({'key': k, 'name': m.name(k) or k, 'why': 'no de jure duchy at all', 'chain': []})
        elif ch[0] not in base:
            bad.append({'key': k, 'name': m.name(k) or k, 'why': f'duchy {ch[0]} is not a base title', 'chain': ch[:4]})
        else:
            nb = [x for x in ch[1:] if x not in base]
            if nb:
                bad.append({'key': k, 'name': m.name(k) or k, 'why': f'{nb[0]} above it is not a base title', 'chain': ch[:4]})
    return {'date': dstr(date), 'checked': len(on_map), 'landless': landless, 'bad': sorted(bad, key=lambda x: x['key'])}


# ---------------------------------------------------------------- notes and pins (editor data, not the mod)
NOTES = os.path.join(HERE, 'notes.json')
NOTE_KINDS = ('note', 'idea', 'reminder', 'link', 'todo')


def _notes_load():
    try:
        d = json.load(open(NOTES, encoding='utf-8'))
        return d if isinstance(d, list) else []
    except (OSError, ValueError):
        return []


def _notes_save(lst):
    tmp = NOTES + '.tmp'
    with open(tmp, 'w', encoding='utf-8') as fh:
        json.dump(lst, fh, ensure_ascii=False, indent=1)
    os.replace(tmp, NOTES)


def notes_list():
    """Every note, with the title's name, tier and capital (for placing pins)."""
    m = model()
    out = []
    for n in _notes_load():
        t = m.titles.get(n.get('title'))
        out.append({**n, 'name': (m.name(n['title']) or n['title']), 'tier': n['title'][0] if n.get('title') else '',
                    'capital': t.capital if t else None, 'exists': bool(t)})
    return out


def notes_change(body):
    """action: add | update | delete. Notes are saved at once (editor data in notes.json)."""
    with _lock:
        lst = _notes_load()
        act = body.get('action')
        n = body.get('note') or {}
        now = time.strftime('%Y-%m-%d %H:%M')
        if act == 'add':
            key = str(n.get('title', '')).strip()
            if not KEY_RE.match(key):
                raise ValueError('a note needs a title key')
            kind = n.get('kind') if n.get('kind') in NOTE_KINDS else 'note'
            text = str(n.get('text', '')).strip()
            if not text:
                raise ValueError('the note is empty')
            new = {'id': hashlib.md5(f'{key}{now}{text}{len(lst)}{time.time()}'.encode()).hexdigest()[:10], 'title': key,
                   'kind': kind, 'text': text[:5000], 'pinned': bool(n.get('pinned')), 'done': False,
                   'created': now, 'updated': now}
            lst.append(new)
        elif act in ('update', 'delete'):
            i = next((i for i, x in enumerate(lst) if x.get('id') == n.get('id')), None)
            if i is None:
                raise ValueError('no such note')
            if act == 'delete':
                lst.pop(i)
            else:
                x = lst[i]
                for f in ('text', 'kind', 'pinned', 'done', 'title'):
                    if f in n:
                        if f == 'kind' and n[f] not in NOTE_KINDS:
                            continue
                        if f == 'title' and not KEY_RE.match(str(n[f])):
                            continue
                        x[f] = n[f] if f not in ('text',) else str(n[f]).strip()[:5000]
                x['updated'] = now
        else:
            raise ValueError('unknown notes action')
        _notes_save(lst)
        return {'ok': True, 'notes': notes_list()}


def open_url(url):
    """Open a web link in the default browser (the app's browser pane would open it inside itself)."""
    import webbrowser
    url = str(url).strip()
    if not re.match(r'^https?://', url):
        raise ValueError('only http(s) links open')
    webbrowser.open(url)
    return {'ok': True}


# ---------------------------------------------------------------- tenures: who held a title when, and a character's titles
def _tenures_of(key):
    """[(start, end or None, holder or None)] from the title's holder entries (holder = 0 makes a gap)."""
    m = model()
    hs = [(d, v) for d, f, v, _fi, _li in m.hist.get(key, []) if f == 'holder']
    out = []
    for i, (d, v) in enumerate(hs):
        end = hs[i + 1][0] if i + 1 < len(hs) else None
        if out and out[-1][2] == (None if v == '0' else v) and out[-1][1] == d:
            out[-1] = (out[-1][0], end, out[-1][2])      # the same holder entered again: one tenure
            continue
        out.append((d, end, None if v == '0' else v))
    return out


def _tenure_flags(start, end, cid, ch):
    """Problems of one tenure: missing character, not born at the start, dead before the end (succession then
    takes over in game), a child holder."""
    flags = []
    c = ch.c.get(cid)
    if not c:
        return ['unknown character']
    if c['birth'] and c['birth'] > start:
        flags.append(f"not born yet (born {dstr(c['birth'])})")
    if c['death'] and c['death'] <= start:
        flags.append(f"already dead (died {dstr(c['death'])})")
    elif c['death'] and end and c['death'] < end:
        flags.append(f"dies {dstr(c['death'])}, before the next holder entry ({dstr(end)})")
    if c['birth'] and c['birth'] <= start and (start[0] - c['birth'][0]) < 16:
        flags.append(f"a child ({start[0] - c['birth'][0]}) at the start")
    return flags


def title_tenures(key):
    m, ch = model(), chars()
    out = []
    for start, end, cid in _tenures_of(key):
        if cid is None:
            out.append({'start': dstr(start), 'end': dstr(end) if end else None, 'holder': None, 'flags': []})
            continue
        c = ch.c.get(cid) or {}
        age = start[0] - c['birth'][0] if c.get('birth') else None
        out.append({'start': dstr(start), 'end': dstr(end) if end else None, 'holder': cid, 'name': ch.label(cid) or cid,
                    'birth': dstr(c['birth']) if c.get('birth') else None, 'death': dstr(c['death']) if c.get('death') else None,
                    'age': age, 'flags': _tenure_flags(start, end, cid, ch)})
    return out


_careers, _careers_for = None, None


def _career_index():
    """character -> [(title, start, end)] over every title's history (cached per model)."""
    global _careers, _careers_for
    m = model()
    with _lock:
        if _careers_for is m:
            return _careers
        idx = defaultdict(list)
        for key in m.hist:
            for start, end, cid in _tenures_of(key):
                if cid:
                    idx[cid].append((key, start, end))
        _careers, _careers_for = idx, m
        return idx


def character_detail(cid, date=None):
    m, ch = model(), chars()
    c = ch.c.get(cid)
    tenures = sorted(_career_index().get(cid, []), key=lambda x: (x[1], -TIER_ORDER.get(x[0][0], 0), x[0]))
    held = []
    for key, start, end in tenures:
        held.append({'title': key, 'name': m.name(key) or key, 'tier': key[0], 'start': dstr(start),
                     'end': dstr(end) if end else None, 'flags': _tenure_flags(start, end, cid, ch),
                     'now': bool(date and start <= date and (end is None or date < end))})
    out = {'id': cid, 'exists': bool(c), 'held': held}
    if c:
        out.update(ch.brief(cid, date))
        out['dynasty'] = c.get('dynasty')
        out['dynasty_name'] = ch.dyn.get(c.get('dynasty')) if c.get('dynasty') else None
        out['raw_name'] = c.get('name')
    return out


@pinned
def characters_holding(ids, date):
    """For the tracked characters: the titles each holds at a date (for outlining their land on the map)."""
    st = State(date)
    return {cid: st.held.get(cid, []) for cid in ids}


# ---------------------------------------------------------------- what-if layouts (2026-11-24)
# A layout is every static `title:X = { set_de_jure_liege_title = title:Y }` inside one scripted effect or one
# decision (conditions ignored: the layout is "what this effect could move"). The map state can be recomputed with
# chosen layouts applied on top of the history at a date: region_state(rid, date, whatif=[...]).
_layouts, _layouts_sig = None, None


def effect_layouts():
    """{'effect:NAME' / 'decision:NAME': {'name', 'kind', 'file', 'line', 'edges': [(child, parent, line)]}}."""
    global _layouts, _layouts_sig
    files = [(p, 'effect') for p in M._walk(MOD, 'common/scripted_effects')] + \
            [(p, 'decision') for p in M._walk(MOD, 'common/decisions')]
    sig = hash(tuple(sorted((p, os.path.getmtime(p)) for p, _k in files)))
    with _lock:
        if _layouts is not None and sig == _layouts_sig:
            return _layouts
        out = {}
        for p, kind in files:
            text = pdx.read(p)
            if 'set_de_jure_liege_title' not in text:
                continue
            nodes = pdx.parse(text)
            r = M.rel(p)
            for top in nodes:
                if not (top.key and top.is_block):
                    continue
                edges, paths = [], []

                def walk(ns, path):
                    # path: ((chain id, branch no), ...) for every if/else_if/else chain and random_list option above
                    chain, branch = None, 0
                    for n in ns:
                        if n.key == 'if':
                            chain, branch = id(n), 0
                        elif n.key in ('else_if', 'else') and chain is not None:
                            branch += 1
                        else:
                            chain = None
                        if not n.is_block:
                            continue
                        here = path + ((chain, branch),) if n.key in ('if', 'else_if', 'else') and chain is not None else path
                        if n.key and n.key.startswith('title:') and '$' not in n.key and '.' not in n.key:
                            for c in n.value:
                                if (c.key == 'set_de_jure_liege_title' and not c.is_block and c.value.startswith('title:')
                                        and '$' not in c.value and '.' not in c.value):
                                    edges.append((n.key[6:], c.value[6:], c.line))
                                    paths.append(here)
                        if n.key == 'random_list':
                            walk_options(n.value, here, id(n))
                        else:
                            walk(n.value, here)

                def walk_options(ns, path, rl):
                    for n in ns:
                        if n.is_block:
                            walk(n.value, path + ((rl, id(n)),) if n.key and n.key.isdigit() else path)
                walk(top.value, ())
                if edges:
                    out[f'{kind}:{top.key}'] = {'name': top.key, 'kind': kind, 'file': r, 'line': top.line, 'edges': edges,
                                                'paths': paths}
        _layouts, _layouts_sig = out, sig
        return out


def exclusive_paths(a, b):
    """True when two moves can never both run: different branches of one if/else chain or random_list."""
    da = dict(a)
    return any(k in da and da[k] != v for k, v in b)


def whatif_search(q='', limit=60):
    """Layouts whose name or file matches q (case-insensitive words), most edges first."""
    words = [w for w in (q or '').lower().split() if w]
    res = []
    for lid, L in effect_layouts().items():
        hay = (lid + ' ' + L['file']).lower()
        if all(w in hay for w in words):
            res.append({'id': lid, 'name': L['name'], 'kind': L['kind'], 'file': L['file'], 'line': L['line'],
                        'edges': len(L['edges'])})
    res.sort(key=lambda x: (-x['edges'], x['id']))
    return res[:limit]


def whatif_overrides(ids):
    """(overrides {child: parent}, conflicts {child: [(parent, layout id)]}, unknown ids). Later layouts win."""
    lays = effect_layouts()
    over, seen, conflicts, unknown = {}, defaultdict(list), {}, []
    for lid in ids:
        L = lays.get(lid)
        if not L:
            unknown.append(lid)
            continue
        for child, parent, _line in L['edges']:
            if parent not in [x[0] for x in seen[child]]:
                seen[child].append((parent, lid))
            over[child] = parent
    for child, v in seen.items():
        if len(v) > 1:
            conflicts[child] = v
    return over, conflicts, unknown


def chain_whatif(m, key, date, over, limit=8):
    """De jure chain like model.chain_at, with what-if overrides applied first: [liege, its liege, ...]."""
    out, cur, seen = [], key, {key}
    while cur and len(out) < limit:
        lg = over.get(cur) or m.dejure_at(cur, date)[0]
        if not lg or lg in seen:
            break
        out.append(lg)
        seen.add(lg)
        cur = lg
    return out


# ---------------------------------------------------------------- checks panel (2026-11-24)
@pinned
def run_checks(date=(6066, 9, 26)):
    """Mod-wide checks for the Checks tab. Returns {'date', 'checks': [{'id', 'title', 'severity', 'help', 'items':
    [{'msg', 'file', 'line', 'title'}], 'count'}]} (items capped at 300 per check)."""
    m = model()
    checks = []

    def add(cid, title, sev, help_, items):
        checks.append({'id': cid, 'title': title, 'severity': sev, 'help': help_, 'count': len(items), 'items': items[:300]})

    add('parse', 'Brace problems', 'error', 'Stray or missing braces; the editor tolerates them, the game may not.',
        [{'msg': msg, 'file': f, 'line': l} for f, l, msg in m.parse_errors])
    add('dup', 'Titles defined twice', 'warning', 'The later definition wins in game; the editor keeps the first.',
        [{'msg': f'{k} is defined again (first at {f1}:{l1})', 'file': f2, 'line': l2, 'title': k} for k, (f1, l1), (f2, l2) in m.dup_defs])
    # set titles: loc and title type
    set_titles = set()
    for s in m.sets.values():
        set_titles |= set(s['titles'])
    noloc = [t for t in sorted(set_titles) if t in m.titles and m.name(t) is None]
    add('loc', 'Set titles without a name', 'warning', 'No localisation key: the game shows the raw key.',
        [{'msg': f'{t} has no name', 'file': m.titles[t].file, 'line': m.titles[t].line, 'title': t} for t in noloc])
    notype = [t for t in sorted(set_titles) if t in m.titles and 'type' not in m.titles[t].props]
    add('type', 'Set titles without a title type', 'warning',
        "No `type =` line: rerun `core.py regen` (title_types_from_registry.py --write).",
        [{'msg': f'{t} has no type', 'file': m.titles[t].file, 'line': m.titles[t].line, 'title': t} for t in notype])
    # de jure loops at the date
    loops = []
    for k in m.dejure:
        cur, seen = k, [k]
        for _ in range(10):
            lg = m.dejure_at(cur, date)[0]
            if not lg:
                break
            if lg in seen:
                src = m.dejure_at(cur, date)[1]
                f, l = src if isinstance(src, tuple) else (m.titles[cur].file, m.titles[cur].line) if cur in m.titles else ('', 0)
                if seen[0] == min(seen[seen.index(lg):]):  # report each loop once
                    loops.append({'msg': ' > '.join(seen[seen.index(lg):] + [lg]), 'file': f, 'line': l, 'title': cur})
                break
            seen.append(lg)
            cur = lg
    add('loop', f'De jure loops at {dstr(date)}', 'error', 'A title that is, through its lieges, its own de jure liege.', loops)
    # landed counties with holder = 0 (LR rule: end a tenure another way)
    h0 = []
    for k, entries in m.hist.items():
        if k[0] != 'c' or k not in m.titles or not any(
                m.titles[b].province is not None for b in m.titles[k].children if b in m.titles):
            continue  # no barony with a province: a landless county (merchant / nf_ families)
        for d, fld, val, f, l in entries:
            if fld == 'holder' and val == '0':
                h0.append({'msg': f'{k} {dstr(d)}: holder = 0', 'file': f, 'line': l, 'title': k})
    add('holder0', 'Landed counties with holder = 0', 'warning',
        'A landed county cannot be left unheld in history; end the tenure with another holder.', h0)
    # layouts: a title moved twice to different lieges inside one effect or decision, and unknown titles
    twice, unknown = [], []
    for lid, L in effect_layouts().items():
        par = {}
        for (child, parent, line), path in zip(L['edges'], L['paths']):
            for p0, l0, path0 in par.get(child, ()):
                # branch-aware (2026-11-24): moves in different branches of one if/else chain or random_list never both run
                if p0 != parent and not exclusive_paths(path0, path):
                    twice.append({'msg': f"{L['name']}: {child} goes to {p0} (line {l0}) and to {parent}",
                                  'file': L['file'], 'line': line, 'title': child})
                    break
            par.setdefault(child, []).append((parent, line, path))
            for t in (child, parent):
                if t not in m.titles:
                    unknown.append({'msg': f"{L['name']}: unknown title {t}", 'file': L['file'], 'line': line})
    add('twice', 'Titles moved twice in one layout', 'warning',
        'One effect or decision can send a title to two different lieges on the same run (the later line wins). '
        'Moves in different branches of one if/else chain or random_list are not counted.', twice)
    add('unknown', 'Unknown titles in layouts', 'error', 'A layout moves a title that is not defined in landed_titles.', unknown)
    return {'date': dstr(date), 'checks': checks}


# ---------------------------------------------------------------- command line (2026-11-24)
# The follow-up steps every set generator used to repeat by hand, and scripted history edits, in one place:
#   python title_history_editor/core.py regen                  title types, own-name triggers, classification triggers
#                                                               (+ the rules doc table), then the Title Set Map tools
#   python title_history_editor/core.py history-set TITLE DATE FIELD VALUE [--file history/titles/...]
#                                                               one dated history entry through plan/apply (backup + undo)
#   python title_history_editor/core.py check                  parse problems and duplicate title definitions
REGEN_STEPS = [
    ('tools/title_types_from_registry.py', ['--write']),
    ('tools/dynastic_realm_names/gen_own_name_triggers.py', []),
    ('classification', None),  # LR_title_classification_triggers.txt and the rules doc table, from the registry
    ('tools/gen_title_set_map.py', []),
    ('tools/gen_title_set_preview.py', []),
    ('tools/gen_title_set_map_gui.py', []),
]


def write_classification():
    """Writes the classification triggers and the rules doc table from the registry (what a registry save does)."""
    reg = registry()
    trig, problems = classification_triggers(reg)
    if problems:
        raise ValueError('; '.join(problems))
    p = fpath(CLASS_TRIGGERS)
    open(p, 'w', encoding='utf-8-sig', newline='\n').write(trig.lstrip('\ufeff'))
    doc = fpath(RULES_DOC)
    if os.path.exists(doc):
        t = open(doc, encoding='utf-8').read()
        new = classification_doc(reg)
        if DOC_START in t and DOC_END in t:
            a, b = t.index(DOC_START), t.index(DOC_END) + len(DOC_END)
            t = t[:a] + new + t[b:]
        else:
            t = t.rstrip('\n') + '\n\n' + new + '\n'
        open(doc, 'w', encoding='utf-8').write(t)
    return f'{CLASS_TRIGGERS} and the rules doc table'


def regen(verbose=True):
    """Runs REGEN_STEPS in order; stops at the first failure. Returns [(step, ok, last output line)]."""
    import subprocess
    out = []
    for script, args in REGEN_STEPS:
        if script == 'classification':
            try:
                invalidate()
                out.append((script, True, write_classification()))
            except Exception as e:  # noqa
                out.append((script, False, str(e)))
        elif not os.path.isfile(os.path.join(ROOT, script)):
            out.append((script, False, 'needs the LR workspace tools folder (set LR_WORKSPACE to it)'))
        else:
            r = subprocess.run([sys.executable, os.path.join(ROOT, script)] + args, cwd=ROOT, capture_output=True,
                               env={**os.environ, 'PYTHONIOENCODING': 'utf-8'}, timeout=900)
            lines = (r.stdout.decode('utf-8', 'replace') + r.stderr.decode('utf-8', 'replace')).strip().splitlines()
            out.append((script, r.returncode == 0, lines[-1] if lines else ''))
        if verbose:
            s, ok, last = out[-1]
            print(('ok    ' if ok else 'FAIL  ') + s + (f'  | {last}' if last else ''), flush=True)
        if not out[-1][1]:
            break
    invalidate()
    return out


def history_set(title, date, field, value, block_file=None):
    """One history entry, planned and applied like an editor edit (backup, undo log). Returns apply()'s result."""
    op = {'op': 'set', 'title': title, 'date': date, 'field': field, 'value': value}
    if block_file:
        op['block_file'] = block_file
    pl = plan([op])
    if pl['errors']:
        return {'ok': False, 'errors': pl['errors']}
    return apply([op], {rel: info['hash'] for rel, info in pl['files'].items()})


def _cli(argv):
    import argparse
    ap = argparse.ArgumentParser(prog='core.py', description='Title History Editor from the command line')
    sub = ap.add_subparsers(dest='cmd', required=True)
    sub.add_parser('regen', help='title types, own-name triggers, classification triggers, Title Set Map tools')
    hs = sub.add_parser('history-set', help='set one dated history field (with backup and undo)')
    hs.add_argument('title')
    hs.add_argument('date')
    hs.add_argument('field', choices=FIELDS)
    hs.add_argument('value')
    hs.add_argument('--file', help='history file for a title with no history block yet')
    sub.add_parser('check', help='parse problems and duplicate title definitions')
    a = ap.parse_args(argv)
    if a.cmd == 'regen':
        return 0 if all(ok for _s, ok, _l in regen()) else 1
    if a.cmd == 'history-set':
        r = history_set(a.title, a.date, a.field, a.value, a.file)
        print(json.dumps({k: v for k, v in r.items() if k in ('ok', 'errors', 'written', 'notes', 'warnings')},
                         ensure_ascii=False, indent=1))
        return 0 if r.get('ok') else 1
    if a.cmd == 'check':
        m = model()
        for f, line, msg in m.parse_errors:
            print(f'{f}:{line}: {msg}')
        for key, (f1, l1), (f2, l2) in m.dup_defs:
            print(f'{f2}:{l2}: {key} is defined again (first at {f1}:{l1})')
        print(f'{len(m.parse_errors)} parse problems, {len(m.dup_defs)} duplicate title definitions')
        return 1 if m.parse_errors else 0


if __name__ == '__main__':
    sys.exit(_cli(sys.argv[1:]))

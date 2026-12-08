"""Loads the Lux Renata Dev mod into a model the checks, inspector, map and builder share.

Reads only the live mod folder (the mod replaces common/landed_titles, history/titles and map_data), plus vanilla
localization files the mod does not shadow, so title names resolve. Rebuilt when any watched file changes.
"""
import os, re, time, threading
from collections import defaultdict
import pdx

# ---------- where this user's CK3 game folder and Lux Renata mod folder are (LR 2026-12-08) ----------
# Each is looked for in this order: an environment variable (CK3_GAME / LR_MOD), lr_paths.json (written by the
# toolkit's Folders dialog), then an automatic search, so the toolkit works on any team member's PC.
PATHS_FILE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'lr_paths.json')
GAME_TAIL = 'steamapps/common/Crusader Kings III/game'
MOD_NAME = 'lux renata'
MISSING = '<not found>'   # a path that never exists, so file walks find nothing instead of failing


def _norm(p):
    return os.path.normpath(os.path.expandvars(p)).replace(os.sep, '/').rstrip('/') if p else p


def saved_paths():
    try:
        import json
        d = json.load(open(PATHS_FILE, encoding='utf-8'))
        return d if isinstance(d, dict) else {}
    except (OSError, ValueError):
        return {}


def save_paths(game=None, mod=None):
    """Store folder choices in lr_paths.json; '' clears one (back to the automatic search). Used after a restart."""
    import json
    d = saved_paths()
    for k, v in (('game', game), ('mod', mod)):
        if v is None:
            continue
        if v.strip():
            d[k] = _norm(v.strip().strip('"'))
        else:
            d.pop(k, None)
    with open(PATHS_FILE, 'w', encoding='utf-8') as f:
        json.dump(d, f, indent=1)
    return d


def _reg(key, name):
    """A Windows registry value from HKCU, then HKLM; None elsewhere or if missing."""
    try:
        import winreg
    except ImportError:
        return None
    for hive in (winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE):
        try:
            with winreg.OpenKey(hive, key) as k:
                return winreg.QueryValueEx(k, name)[0]
        except OSError:
            continue
    return None


def steam_libraries():
    """Steam's install folder (from the registry) and every library its libraryfolders.vdf lists, then common folders."""
    roots = []
    for v in (_reg(r'Software\Valve\Steam', 'SteamPath'), _reg(r'SOFTWARE\WOW6432Node\Valve\Steam', 'InstallPath'),
              _reg(r'SOFTWARE\Valve\Steam', 'InstallPath'), 'C:/Program Files (x86)/Steam', 'C:/Program Files/Steam'):
        v = _norm(v)
        if v and os.path.isdir(v) and v.lower() not in [r.lower() for r in roots]:
            roots.append(v)
    libs = list(roots)
    for s in roots:
        vdf = os.path.join(s, 'steamapps', 'libraryfolders.vdf')
        if os.path.isfile(vdf):
            for m in re.findall(r'"path"\s+"([^"]+)"', open(vdf, encoding='utf-8', errors='replace').read()):
                p = _norm(m.replace('\\\\', '\\'))
                if p and p.lower() not in [x.lower() for x in libs]:
                    libs.append(p)
    for d in 'CDEFGHIJ':
        for p in (f'{d}:/SteamLibrary', f'{d}:/Steam', f'{d}:/Games/Steam', f'{d}:/Games/SteamLibrary', f'{d}:/Program Files (x86)/Steam'):
            if p.lower() not in [x.lower() for x in libs] and os.path.isdir(p):
                libs.append(p)
    return libs


def documents_folders():
    """This user's Documents folder(s): the real one from the registry (it may be moved or on OneDrive), then defaults."""
    out = []
    home = os.path.expanduser('~')
    for v in (_reg(r'Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders', 'Personal'),
              _reg(r'Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders', 'Personal'),
              os.path.join(home, 'Documents'), os.path.join(home, 'OneDrive', 'Documents')):
        v = _norm(v)
        if v and os.path.isdir(v) and v.lower() not in [x.lower() for x in out]:
            out.append(v)
    return out


def _is_game(p):
    return bool(p) and os.path.isdir(os.path.join(p, 'common', 'landed_titles'))


def _is_mod(p):
    return bool(p) and os.path.isfile(os.path.join(p, 'descriptor.mod')) and os.path.isdir(os.path.join(p, 'common'))


def lux_renata_mods():
    """[(folder, name)] of mods in each Documents CK3 mod folder whose folder or descriptor name says Lux Renata."""
    out = []
    for doc in documents_folders():
        md = os.path.join(doc, 'Paradox Interactive', 'Crusader Kings III', 'mod')
        if not os.path.isdir(md):
            continue
        for n in sorted(os.listdir(md)):
            p = os.path.join(md, n)
            if not _is_mod(p):
                continue
            try:
                m = re.search(r'^\s*name\s*=\s*"([^"]*)"', open(os.path.join(p, 'descriptor.mod'), encoding='utf-8-sig', errors='replace').read(), re.M)
            except OSError:
                continue
            name = m.group(1) if m else n
            if MOD_NAME in (name + ' ' + n).lower() and _norm(p) not in [x[0] for x in out]:
                out.append((_norm(p), name))
    # the dev mod first, then shorter names (release copies and sub-mods last)
    out.sort(key=lambda x: (os.path.basename(x[0]).lower() != 'lux renata dev', len(x[1])))
    return out


def _find_game():
    s = saved_paths()
    for p, how in ((os.environ.get('CK3_GAME'), 'CK3_GAME variable'), (s.get('game'), 'set in Folders')):
        if _is_game(_norm(p)):
            return _norm(p), how
    for lib in steam_libraries():
        p = _norm(os.path.join(lib, GAME_TAIL))
        if _is_game(p):
            return p, f'found in the Steam library {lib}'
    return None, 'not found: set it in Folders'


def _find_mod():
    s = saved_paths()
    for p, how in ((os.environ.get('LR_MOD'), 'LR_MOD variable'), (s.get('mod'), 'set in Folders')):
        if _is_mod(_norm(p)):
            return _norm(p), how
    d = os.path.dirname(os.path.abspath(__file__))
    for _ in range(6):
        if _is_mod(d):
            return _norm(d), 'the toolkit is inside this mod'
        d = os.path.dirname(d)
    c = lux_renata_mods()
    if c:
        return c[0][0], f'found in Documents ("{c[0][1]}")'
    return None, 'not found: set it in Folders'


_g, _gh = _find_game()
_m, _mh = _find_mod()
FOUND = {'game': {'path': _g, 'how': _gh}, 'mod': {'path': _m, 'how': _mh}}
GAME = _g or MISSING
MOD = _m or MISSING


def paths_info():
    """What the Folders dialog shows: the folders in use, how each was found, and the alternatives seen."""
    return {'found': FOUND, 'saved': saved_paths(), 'file': PATHS_FILE.replace(os.sep, '/'),
            'steam_libraries': steam_libraries(), 'documents': documents_folders(),
            'games': [p for p in (_norm(os.path.join(l, GAME_TAIL)) for l in steam_libraries()) if _is_game(p)],
            'mods': [{'path': p, 'name': n} for p, n in lux_renata_mods()]}

TIER_ORDER = {'b': 0, 'c': 1, 'd': 2, 'k': 3, 'e': 4, 'h': 5}
TIER_NAME = {'b': 'barony', 'c': 'county', 'd': 'duchy', 'k': 'kingdom', 'e': 'empire', 'h': 'hegemony'}
TITLE_RE = re.compile(r"^[bcdkeh]_[\w\-']+$")

# De jure layers (memory: medieval-title-set). Year 936 AD is 5936 in Lux Renata dates.
ERAS = [
    ((1700, 1, 1), 'Bronze'),
    ((3800, 1, 1), 'Classical'),
    ((4677, 1, 1), 'Hellenistic'),
    ((4974, 1, 1), 'Early Roman'),
    ((5286, 1, 1), 'Late Roman'),
    ((5476, 1, 1), 'Medieval (West)'),
    ((5641, 1, 1), 'Medieval (East)'),
    ((5936, 1, 1), '936 / Warlord (Latin West, Greek East)'),
    ((5986, 1, 1), 'Warlord (Near East, North, Africa)'),
    ((6036, 1, 1), 'Warlord (rest)'),
    ((6066, 1, 1), '1066'),
]

WATCH = ['common/landed_titles', 'history/titles', 'common/scripted_triggers', 'common/scripted_effects',
         'common/scripted_rules', 'common/modifiers', 'common/opinion_modifiers', 'localization/english',
         'localization/replace/english']


def tier(key):
    return key[0] if key and TITLE_RE.match(key) else None


def rel(path):
    p = path.replace('\\', '/')
    return p[len(MOD) + 1:] if p.startswith(MOD) else p


def _walk(root, sub, exts=('.txt',)):
    base = os.path.join(root, sub)
    for dp, dn, fn in os.walk(base):
        for f in fn:
            if f.endswith(exts):
                yield os.path.join(dp, f).replace('\\', '/')


def signature():
    sig = []
    for sub in WATCH:
        for p in _walk(MOD, sub, ('.txt', '.yml')):
            try:
                sig.append((p, os.path.getmtime(p)))
            except OSError:
                pass
    return hash(tuple(sorted(sig)))


class Title:
    __slots__ = ('key', 'tier', 'parent', 'children', 'file', 'line', 'end_line', 'capital', 'color', 'province',
                 'landless', 'own_text_has', 'props')

    def __init__(self, key, file, line):
        self.key, self.tier, self.file, self.line = key, key[0], file, line
        self.parent, self.children, self.capital, self.color, self.province = None, [], None, None, None
        self.landless, self.end_line, self.own_text_has, self.props = False, line, set(), {}


class Model:
    def __init__(self):
        t0 = time.time()
        self.titles = {}
        self.dup_defs = []           # (key, first (file,line), second (file,line))
        self.parse_errors = []       # (file, line, message): brace problems and unparseable files (2026-11-24)
        self.hist_blocks = defaultdict(list)    # title -> [(file, line)]
        self.hist = defaultdict(list)           # title -> [(date, field, value, file, line)]
        self.hist_dates = defaultdict(list)     # title -> [(date, file, line, fields)]
        self.loc = {}
        self.loc_src = {}
        self.sets = {}               # set -> {'titles': set(), 'trigger': (file, line), ...}
        self.groups = {}             # group -> set(titles)
        self.title_vars = defaultdict(set)      # variable -> titles
        self.scripted_triggers = {}  # name -> (nodes, file, line, text)
        self.file_text = {}
        self._load_landed()
        self._load_history()
        self._load_triggers_and_vars()
        self._resolve_sets()
        self._load_loc()
        self.province_county = {}
        for t in self.titles.values():
            if t.tier == 'b' and t.province is not None:
                c = t.parent
                while c and self.titles[c].tier != 'c':
                    c = self.titles[c].parent
                if c:
                    self.province_county[t.province] = c
        self.load_seconds = round(time.time() - t0, 1)

    # ---------- landed titles ----------
    def _load_landed(self):
        for path in sorted(_walk(MOD, 'common/landed_titles')):
            text = pdx.read(path)
            self.file_text[rel(path)] = text
            nodes = self._parse(text, rel(path))
            if nodes is None:
                continue
            self._walk_titles(nodes, None, rel(path))

    def _parse(self, text, r):
        """Parse one file; brace problems and exceptions go to self.parse_errors as (file, line, message) instead of
        being dropped (2026-11-24). Returns None only when the parser itself failed."""
        errs = []
        try:
            nodes = pdx.parse(text, errs)
        except Exception as e:  # noqa
            self.parse_errors.append((r, 0, f'could not be parsed: {e}'))
            return None
        self.parse_errors += [(r, line, msg) for line, msg in errs[:20]]
        return nodes

    def _walk_titles(self, nodes, parent, file):
        for n in nodes:
            if not (n.key and n.is_block and TITLE_RE.match(n.key)):
                continue
            key = n.key
            if key in self.titles:
                old = self.titles[key]
                self.dup_defs.append((key, (old.file, old.line), (file, n.line)))
            t = Title(key, file, n.line)
            t.parent = parent
            for c in n.value:
                if c.key == 'capital' and not c.is_block:
                    t.capital = c.value
                elif c.key == 'color' and c.is_block:
                    nums = [x for x in pdx.values(c.value)]
                    kind = next((x.value for x in c.value if x.key == '__color__'), 'rgb')
                    try:
                        nums = [float(x) for x in nums[:3]]
                        if kind == 'rgb' or all(v > 1 for v in nums):
                            t.color = tuple(int(v) for v in nums)
                        else:
                            import colorsys
                            r, g, b = colorsys.hsv_to_rgb(*nums)
                            t.color = (int(r * 255), int(g * 255), int(b * 255))
                    except Exception:
                        pass
                elif c.key == 'province' and not c.is_block:
                    try:
                        t.province = int(c.value)
                    except ValueError:
                        pass
                elif c.key == 'landless' and c.value == 'yes':
                    t.landless = True
                elif c.key == 'can_create' and c.is_block:
                    t.own_text_has.update(_flatten_words(c.value))
                elif c.key and not c.is_block:
                    t.props[c.key] = c.value
            self.titles[key] = t
            if parent:
                self.titles[parent].children.append(key)
            self._walk_titles(n.value, key, file)

    # ---------- history ----------
    def _load_history(self):
        for path in sorted(_walk(MOD, 'history/titles')):
            text = pdx.read(path)
            r = rel(path)
            self.file_text[r] = text
            nodes = self._parse(text, r)
            if nodes is None:
                continue
            for n in nodes:
                if not (n.key and n.is_block and TITLE_RE.match(n.key)):
                    continue
                self.hist_blocks[n.key].append((r, n.line))
                for e in n.value:
                    d = pdx.as_date(e.key) if e.key else None
                    if not d or not e.is_block:
                        continue
                    fields = {}
                    for f in e.value:
                        if f.key in ('de_jure_liege', 'holder', 'liege', 'government') and not f.is_block:
                            self.hist[n.key].append((d, f.key, f.value, r, f.line))
                            fields.setdefault(f.key, []).append(f.value)
                        elif f.key and f.key != 'effect':
                            fields.setdefault(f.key, []).append(f.value if not f.is_block else '{…}')
                        elif f.key == 'effect':
                            fields.setdefault('effect', []).append('{…}')
                    self.hist_dates[n.key].append((d, r, e.line, fields))
        for k in self.hist:
            self.hist[k].sort(key=lambda x: (x[0], x[3], x[4]))
        self.dejure = {}
        for k, v in self.hist.items():
            dj = [(d, val, f, l) for d, fld, val, f, l in v if fld == 'de_jure_liege']
            if dj:
                self.dejure[k] = dj

    def dejure_at(self, key, date):
        """De jure liege of `key` at `date`: the last de_jure_liege history entry on or before the date, else the
        landed parent. Returns (liege or None, source) where source is 'landed' or (file, line)."""
        best = None
        for d, val, f, l in self.dejure.get(key, ()):
            if d <= date:
                best = (None if val == '0' else val, (f, l))
            else:
                break
        if best:
            return best
        t = self.titles.get(key)
        return (t.parent if t else None, 'landed')

    def chain_at(self, key, date, limit=8):
        out = []
        cur = key
        seen = set()
        while cur and len(out) < limit and cur not in seen:
            seen.add(cur)
            liege, src = self.dejure_at(cur, date)
            if not liege:
                break
            out.append((liege, src))
            cur = liege
        return out

    def ancestor_at(self, key, date, want_tier):
        cur = key
        for _ in range(8):
            liege, _src = self.dejure_at(cur, date)
            if not liege:
                return None
            if tier(liege) == want_tier:
                return liege
            if TIER_ORDER.get(tier(liege), 9) > TIER_ORDER[want_tier]:
                return None
            cur = liege
        return None

    # ---------- triggers, title variables ----------
    def _load_triggers_and_vars(self):
        for path in _walk(MOD, 'common/scripted_triggers'):
            text = pdx.read(path)
            r = rel(path)
            self.file_text[r] = text
            nodes = self._parse(text, r)
            if nodes is None:
                continue
            for n in nodes:
                if n.key and n.is_block:
                    self.scripted_triggers[n.key] = (n.value, r, n.line)
        varpat = re.compile(r"title:([\w\-']+)\s*=\s*\{\s*set_variable\s*=\s*(?:\{\s*name\s*=\s*)?(\w+)")
        for sub in ('common/scripted_effects', 'common/on_action'):
            for path in _walk(MOD, sub):
                text = pdx.read(path)
                self.file_text[rel(path)] = text
                for m in varpat.finditer(text):
                    self.title_vars[m.group(2)].add(m.group(1))
        for p in ('common/scripted_rules/00_rules.txt', 'common/modifiers/LR_title_set_modifiers.txt',
                  'common/opinion_modifiers/LR_title_set_opinions.txt'):
            fp = os.path.join(MOD, p)
            if os.path.exists(fp):
                self.file_text[p] = pdx.read(fp)

    def trigger_titles(self, name, _seen=None):
        """Titles a title-scope trigger matches: `this = title:x`, `has_variable = v` and nested scripted triggers."""
        _seen = _seen or set()
        if name in _seen or name not in self.scripted_triggers:
            return set()
        _seen.add(name)
        out = set()

        def walk(nodes):
            for n in nodes:
                if n.is_block:
                    walk(n.value)
                    continue
                if n.key == 'this' and n.value.startswith('title:'):
                    out.add(n.value[6:])
                elif n.key == 'has_variable':
                    out.update(self.title_vars.get(n.value, ()))
                elif n.key and n.value == 'yes' and n.key in self.scripted_triggers:
                    out.update(self.trigger_titles(n.key, _seen))
        walk(self.scripted_triggers[name][0])
        return out

    def _resolve_sets(self):
        for name, (nodes, f, line) in self.scripted_triggers.items():
            m = re.match(r'^LR_title_set_(\w+)_title_trigger$', name)
            if m:
                s = m.group(1)
                self.sets[s] = {'titles': self.trigger_titles(name), 'trigger': (f, line),
                                'native': f'LR_title_set_{s}_native_trigger' in self.scripted_triggers,
                                'outsider': f'LR_title_set_{s}_outsider_trigger' in self.scripted_triggers}
            m = re.match(r'^LR_title_group_(\w+)_trigger$', name)
            if m:
                self.groups[m.group(1)] = self.trigger_titles(name)
        self.title_set = defaultdict(list)
        for s, d in self.sets.items():
            for t in d['titles']:
                self.title_set[t].append(s)
        self.title_group = defaultdict(list)
        for g, ts in self.groups.items():
            for t in ts:
                self.title_group[t].append(g)

    def trigger_text(self, name):
        if name not in self.scripted_triggers:
            return None
        _n, f, line = self.scripted_triggers[name]
        lines = self.file_text[f].split('\n')
        out, depth, started = [], 0, False
        for l in lines[line - 1:]:
            out.append(l)
            code = l.split('#', 1)[0]
            depth += code.count('{') - code.count('}')
            if '{' in code:
                started = True
            if started and depth <= 0:
                break
        return '\n'.join(out)

    # ---------- localization ----------
    def _load_loc(self):
        keypat = re.compile(r'^\s*([\w\.\-\']+):\d*\s*"(.*)"', re.M)
        mod_rel = set()
        files = []
        for sub in ('localization/english', 'localization/replace/english'):
            for p in _walk(MOD, sub, ('.yml',)):
                files.append((p, True))
                mod_rel.add(p[len(MOD) + 1:].lower())
        for p in _walk(GAME, 'localization/english', ('.yml',)):
            r = p[len(GAME) + 1:].lower()
            if r not in mod_rel:
                files.insert(0, (p, False))
        for p, is_mod in files:
            try:
                text = pdx.read(p)
            except OSError:
                continue
            src = rel(p) if is_mod else 'vanilla:' + p[len(GAME) + 1:]
            for m in keypat.finditer(text):
                k = m.group(1)
                if is_mod or k not in self.loc:
                    self.loc[k] = m.group(2)
                    self.loc_src[k] = src

    def name(self, key):
        v = self.loc.get(key)
        if v is None:
            return None
        for _ in range(3):
            v2 = re.sub(r'\$(\w+)\$', lambda m: self.loc.get(m.group(1), m.group(0)), v)
            if v2 == v:
                break
            v = v2
        return re.sub(r'#\w+ |#!|\[[^\]]*\]', '', v)


def _flatten_words(nodes):
    out = set()
    for n in nodes:
        if n.key:
            out.add(n.key)
        if n.is_block:
            out |= _flatten_words(n.value)
        elif n.value:
            out.add(n.value)
    return out


_model, _sig, _lock = None, None, threading.Lock()


def get(force=False):
    global _model, _sig
    with _lock:
        s = signature()
        if force or _model is None or s != _sig:
            _model = Model()
            _sig = s
        return _model

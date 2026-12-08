"""Province history for the Title History Editor (LR 2026-12-05, user: "can we add province history to the editor").

Reading: every history/provinces block (`<province id> = { ... }`): its undated fields, its dated entries and the
state at a date (culture, rite, holding, province_size). Districts, buildings and effects are shown, not edited.
Writing: two queue ops, planned like the title ops (diff preview, backup, undo):
  prov_set    {province, date, field, value}   date 'base' sets the undated field at the top of the block
  prov_remove {province, date, field, value}
Fields: culture, rite (LR provinces use `rite =` for the faith), holding, province_size. One block per province:
a province with two blocks is refused, as with titles. Each file keeps its BOM and CRLF state (core.encode).
"""
import colorsys
import hashlib
import os
import re
from bisect import bisect_right

import core as C

MOD = C.MOD
SUB = 'history/provinces'
NEW_FILE = 'history/provinces/zz_LR_missing_provinces.txt'
FIELDS = ('culture', 'rite', 'holding', 'province_size')
FAITH_ALIASES = ('rite', 'faith', 'religion')
NUM_RE = re.compile(r'^\d+$')
VALUE_RE = re.compile(r"^[\w\-.']+$")
HOLDING_COLORS = {
    'castle_holding': (176, 64, 56), 'city_holding': (64, 132, 196), 'church_holding': (226, 196, 84),
    'tribal_holding': (120, 150, 70), 'temple_citadel_holding': (150, 90, 190), 'nomad_holding': (200, 140, 70),
    'herder_holding': (160, 120, 80), 'none': (150, 150, 150),
}


def game_dir():
    """The vanilla game folder, as title_set_app/model.py finds it (None if it is not installed)."""
    return C.VANILLA if os.path.isdir(C.VANILLA) else None


# ---------------------------------------------------------------- reading
_data, _sig = None, None


def _line_of(starts, pos):
    return bisect_right(starts, pos)


def data():
    """pid -> {file, line, nblocks, base: [(field, value)], blocks: [summary], entries: [...]}, refreshed when a file
    under history/provinces changes."""
    global _data, _sig
    with C._lock:
        s = C._sig_dir(SUB)
        if _data is not None and s == _sig:
            return _data
        out = {}
        for p in C.M._walk(MOD, SUB):
            rel = os.path.relpath(p, MOD).replace('\\', '/')
            try:
                text = open(p, encoding='utf-8-sig', errors='replace').read().replace('\r\n', '\n')
            except OSError:
                continue
            starts = [0] + [i + 1 for i, ch in enumerate(text) if ch == '\n']
            for n in C.parse_spans(text):
                if not (n.key and NUM_RE.match(n.key) and n.block):
                    continue
                pid = int(n.key)
                rec = out.get(pid)
                if rec:
                    rec['nblocks'] += 1
                    rec['other_blocks'].append(f'{rel}:{_line_of(starts, n.kpos)}')
                    continue
                rec = {'file': rel, 'line': _line_of(starts, n.kpos), 'nblocks': 1, 'other_blocks': [],
                       'base': [], 'blocks': [], 'entries': []}
                for f in n.val:
                    if not f.key:
                        continue
                    if f.block and C.DATE_RE.match(f.key):
                        e = {'date': C.pdx.as_date(f.key), 'line': _line_of(starts, f.kpos), 'fields': [], 'blocks': []}
                        for g in f.val:
                            if not g.key:
                                continue
                            if g.block:
                                e['blocks'].append(_summary(g))
                            else:
                                e['fields'].append((_norm(g.key), g.val))
                        rec['entries'].append(e)
                    elif f.block:
                        rec['blocks'].append(_summary(f))
                    else:
                        rec['base'].append((_norm(f.key), f.val))
                rec['entries'].sort(key=lambda e: e['date'])
                out[pid] = rec
        _data, _sig = out, s
        return out


def _norm(k):
    return 'rite' if k in FAITH_ALIASES else k


def _summary(node):
    """'districts: wine_district 2, walls_district 1' and the like, for blocks the editor doesn't edit."""
    if node.key == 'districts':
        parts = []
        for d in node.val:
            if d.block and d.key == 'district':
                t = next((x.val for x in d.val if x.key == 'type' and not x.block), '?')
                lv = next((x.val for x in d.val if x.key == 'level' and not x.block), '')
                parts.append(f'{t} {lv}'.strip())
        return f"districts: {', '.join(parts) or 'none'}"
    if node.key == 'buildings':
        return 'buildings: ' + ', '.join(str(x.val) for x in node.val if not x.key and not x.block)
    return f'{node.key} {{ … }}'


def state_at(pid, date):
    """{culture, rite, holding, province_size} at a date: the undated fields, then every entry up to the date."""
    rec = data().get(pid)
    st = {}
    if not rec:
        return st
    for k, v in rec['base']:
        if k in FIELDS:
            st[k] = v
    for e in rec['entries']:
        if e['date'] > date:
            break
        for k, v in e['fields']:
            if k in FIELDS:
                st[k] = v
    return st


def legacy():
    """pid -> [(date, 'culture'|'faith', value)] for core.provinces()."""
    out = {}
    for pid, rec in data().items():
        lst = [((0, 0, 0), 'faith' if k == 'rite' else 'culture', v) for k, v in rec['base'] if k in ('culture', 'rite')]
        for e in rec['entries']:
            lst += [(e['date'], 'faith' if k == 'rite' else 'culture', v) for k, v in e['fields'] if k in ('culture', 'rite')]
        out[pid] = lst
    return out


def baronies(county):
    """[(barony key, province id)] of a county, capital first (landed_titles order)."""
    m = C.model()
    t = m.titles.get(county)
    if not t:
        return []
    out = []
    for b in t.children:
        bt = m.titles.get(b)
        if bt and bt.tier == 'b' and bt.province is not None:
            out.append((b, bt.province))
    return out


def county_detail(county, date):
    m = C.model()
    rows = []
    for i, (b, pid) in enumerate(baronies(county)):
        rec = data().get(pid)
        row = {'barony': b, 'name': m.name(b) or b, 'province': pid, 'capital': i == 0,
               'state': state_at(pid, date), 'file': rec['file'] if rec else None, 'line': rec['line'] if rec else None,
               'nblocks': rec['nblocks'] if rec else 0, 'other_blocks': rec['other_blocks'] if rec else [],
               'base': [{'field': k, 'value': v} for k, v in rec['base']] if rec else [],
               'base_blocks': rec['blocks'] if rec else [],
               'entries': [{'date': C.dstr(e['date']), 'line': e['line'],
                            'fields': [{'field': k, 'value': v} for k, v in e['fields']], 'blocks': e['blocks']}
                           for e in rec['entries']] if rec else []}
        rows.append(row)
    return {'county': county, 'date': C.dstr(date), 'provinces': rows}


def county_state(county, date):
    """State of the county capital's province (the map colours counties by it)."""
    b = baronies(county)
    return state_at(b[0][1], date) if b else {}


# ---------------------------------------------------------------- options and colours
_opts = None


def _colour(kind, body, named):
    try:
        if kind is None and body is None:
            return None
        nums = [float(x) for x in body.split()][:3]
        if len(nums) < 3:
            return None
        if kind == 'hsv':
            r, g, b = colorsys.hsv_to_rgb(*nums)
            return [int(r * 255), int(g * 255), int(b * 255)]
        if kind == 'hsv360':
            r, g, b = colorsys.hsv_to_rgb(nums[0] / 360, nums[1] / 100, nums[2] / 100)
            return [int(r * 255), int(g * 255), int(b * 255)]
        if all(x <= 1.0 for x in nums) and any('.' in x for x in body.split()[:3]):
            return [int(x * 255) for x in nums]
        return [int(x) for x in nums]
    except ValueError:
        return None


COLOR_RE = re.compile(r'\bcolor\s*=\s*(?:(rgb|hsv360|hsv)\s*)?\{([^}]*)\}|\bcolor\s*=\s*([A-Za-z_]\w*)')
NAMED_RE = re.compile(r'^\s*(\w+)\s*=\s*(?:(rgb|hsv360|hsv)\s*)?\{([^}]*)\}', re.M)


def options():
    """Valid values and colours: cultures, rites (faith types too), holdings (mod + vanilla)."""
    global _opts
    if _opts:
        return _opts
    roots = [r for r in (game_dir(), MOD) if r]
    named = {}
    for r in roots:
        d = os.path.join(r, 'common/named_colors')
        if os.path.isdir(d):
            for fn in os.listdir(d):
                if fn.endswith('.txt'):
                    t = open(os.path.join(d, fn), encoding='utf-8-sig', errors='replace').read()
                    for mm in NAMED_RE.finditer(t):
                        c = _colour(mm.group(2), mm.group(3), None)
                        if c:
                            named[mm.group(1)] = c
    cols = {'culture': {}, 'rite': {}, 'holding': {}}
    keys = {'culture': set(), 'rite': set(), 'holding': set()}
    for r in roots:
        for sub, kind in (('common/culture/cultures', 'culture'), ('common/religion/rite_types', 'rite'),
                          ('common/religion/faith_types', 'rite'), ('common/holdings', 'holding')):
            d = os.path.join(r, sub)
            if not os.path.isdir(d):
                continue
            for fn in os.listdir(d):
                if not fn.endswith('.txt'):
                    continue
                t = open(os.path.join(d, fn), encoding='utf-8-sig', errors='replace').read()
                for nd in C.parse_spans(t):
                    if not (nd.key and nd.block) or nd.key.startswith('@'):
                        continue
                    keys[kind].add(nd.key)
                    mm = COLOR_RE.search(t, nd.vstart, nd.vend)
                    if mm:
                        c = _colour(mm.group(1), mm.group(2), named) if mm.group(2) is not None else named.get(mm.group(3))
                        if c:
                            cols[kind][nd.key] = c
    keys['holding'].add('none')
    for k, c in HOLDING_COLORS.items():
        cols['holding'][k] = list(c)
    _opts = {'culture': sorted(keys['culture']), 'rite': sorted(keys['rite']), 'holding': sorted(keys['holding']),
             'colors': cols, 'game': game_dir()}
    return _opts


def colour_of(kind, value):
    c = options()['colors'].get(kind, {}).get(value)
    if c:
        return c
    h = hashlib.md5(f'{kind}:{value}'.encode()).digest()
    return [60 + h[0] % 170, 60 + h[1] % 170, 60 + h[2] % 170]


# ---------------------------------------------------------------- writing
def _set_base(text, key, field, value):
    blks = C.find_blocks(text, key)
    if len(blks) != 1:
        raise ValueError(f'province {key}: {len(blks)} blocks in this file')
    blk = blks[0]
    hits = [f for f in blk.val if f.key and not f.block and _norm(f.key) == field]
    if hits:
        f = hits[-1]
        if f.val == value:
            return text, f'province {key}: {field} is already {value}'
        return text[:f.vstart] + value + text[f.vend:], f'province {key}: {field} {f.val} → {value} (undated)'
    first = next((f for f in blk.val if f.key), None)
    if first:
        ls = C._ls(text, first.kpos)
        ind = text[ls:first.kpos] if not text[ls:first.kpos].strip() else '\t'
        return text[:ls] + f'{ind}{field} = {value}\n' + text[ls:], f'province {key}: added {field} = {value} (undated)'
    close = blk.vend - 1
    return text[:close] + f'\n\t{field} = {value}\n' + text[close:], f'province {key}: added {field} = {value} (undated)'


def _remove_base(text, key, field, value=None):
    blks = C.find_blocks(text, key)
    if len(blks) != 1:
        raise ValueError(f'province {key}: {len(blks)} blocks in this file')
    hits = [f for f in blks[0].val if f.key and not f.block and _norm(f.key) == field and (value is None or f.val == value)]
    if not hits:
        raise ValueError(f'province {key}: no undated {field}')
    f = hits[-1]
    ls, le = C._ls(text, f.kpos), C._le(text, f.vend)
    after = text[f.vend:le].strip()
    if not text[ls:f.kpos].strip() and (not after or after.startswith('#')):
        return text[:ls] + text[min(len(text), le + 1):], f'province {key}: removed undated {field} = {f.val}'
    return text[:f.kpos] + text[f.vend:].lstrip(' '), f'province {key}: removed undated {field} = {f.val}'


def _field_key_in_block(text, key, field):
    """The faith field as the block itself writes it (rite / faith / religion); LR uses rite."""
    if field != 'rite':
        return field
    for blk in C.find_blocks(text, key):
        for f in blk.val:
            if f.key in FAITH_ALIASES and not f.block:
                return f.key
            if f.key and f.block and C.DATE_RE.match(f.key):
                for g in f.val:
                    if g.key in FAITH_ALIASES and not g.block:
                        return g.key
    return 'rite'


def plan_op(op, get, notes, warnings, errors):
    kind = op['op']
    key = str(op.get('province', '')).strip()
    field = op.get('field')
    value = str(op.get('value', '')).strip()
    if not NUM_RE.match(key):
        raise ValueError(f'bad province id {key}')
    if field not in FIELDS:
        raise ValueError(f'province {key}: field {field} not editable')
    base = str(op.get('date', '')).strip() in ('base', '', 'undated')
    date = None if base else C.pdate(op['date'])
    if kind == 'prov_set':
        if not value or not VALUE_RE.match(value):
            raise ValueError(f'province {key}: empty or bad value')
        o = options()
        if field == 'province_size':
            if not NUM_RE.match(value):
                raise ValueError(f'province {key}: province_size must be a whole number')
        elif value not in o[field]:
            warnings.append(f'province {key}: {field} {value} is not a known {field} (mod or vanilla)')
        if field == 'holding' and value == 'none':
            m = C.model()
            for county, t in m.titles.items():
                if t.tier == 'c' and baronies(county)[:1] and baronies(county)[0][1] == int(key):
                    warnings.append(f'province {key} is the capital of {county}: holding = none there leaves the county without a holding')
                    break
    rec = data().get(int(key))
    if rec and rec['nblocks'] > 1:
        raise ValueError(f"province {key} has {rec['nblocks']} history blocks ({rec['file']}:{rec['line']}, "
                         f"{', '.join(rec['other_blocks'])}); merge them first")
    if rec:
        f = get(rec['file'])
        if kind == 'prov_set':
            fk = _field_key_in_block(f['new_text'], key, field)
            if base:
                f['new_text'], note = _set_base(f['new_text'], key, fk, value)
            else:
                f['new_text'], note = C.op_set(f['new_text'], key, date, fk, value)
                note = 'province ' + note
        elif kind == 'prov_remove':
            fk = _field_key_in_block(f['new_text'], key, field)
            if base:
                f['new_text'], note = _remove_base(f['new_text'], key, fk, value or None)
            else:
                f['new_text'], note = C.op_remove(f['new_text'], key, date, fk, value or None)
                note = 'province ' + note
        else:
            raise ValueError(f'unknown op {kind}')
    else:
        if kind != 'prov_set':
            raise ValueError(f'province {key} has no history block')
        if not any(t.tier == 'b' and t.province == int(key) for t in C.model().titles.values()):
            raise ValueError(f'province {key} is no barony\'s province')
        f = get(NEW_FILE)
        if C.find_blocks(f['new_text'], key):
            if base:
                f['new_text'], note = _set_base(f['new_text'], key, field, value)
            else:
                f['new_text'], note = C.op_set(f['new_text'], key, date, field, value)
        else:
            if not f['new_text'].endswith('\n'):
                f['new_text'] += '\n'
            inner = f'\t{field} = {value}\n' if base else f'\t{C.dstr(date)} = {{ {field} = {value} }}\n'
            f['new_text'] += f'\n{key} = {{\n{inner}}}\n'
            note = f'province {key}: new block with {field} = {value}'
            warnings.append(f'province {key} had no history block: a new one goes into {NEW_FILE}')
    notes.append(note)

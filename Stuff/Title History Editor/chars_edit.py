"""Character editor for the Title History Editor (LR 2026-11-22, user: edit and create characters, family and
marriages, dynasties and houses; a Characters workspace; new characters go to the file their family uses).

Reading: full_char() gives every editable field of a history/characters block, plus children and spouses.
Writing: three queue ops, planned like the title ops (diff preview, backup, undo):
  char_edit   {id, changes: {field: value}}     edits the character's own block in place
  char_create {id, file, fields...}             appends a new block to the chosen file
  dyn_create  {key, kind: dynasty|house, ...}   a new dynasty or house, its name loc and an optional placeholder CoA
Lines the editor doesn't know (effects, dna, portrait overrides...) are left exactly as they are.
"""
import os
import re
import time
from collections import Counter, defaultdict

import core as C
import pdx

MOD = C.MOD
GAME = C.M.GAME   # LR 2026-12-05: found by title_set_app/model.py (the game moved to D:)
NEW_CHAR_FILE = 'history/characters/LR_editor_characters.txt'
DYN_FILE = 'common/dynasties/LR_editor_dynasties.txt'
HOUSE_FILE = 'common/dynasty_houses/LR_editor_houses.txt'
DYN_LOC = 'localization/english/dynasties/LR_editor_dynasties_l_english.yml'
COA_FILE = 'common/coat_of_arms/coat_of_arms/LR_editor_COAs.txt'
SCALARS = ['name', 'female', 'dynasty', 'dynasty_house', 'culture', 'faith', 'father', 'mother', 'give_nickname',
           'diplomacy', 'martial', 'stewardship', 'intrigue', 'learning', 'prowess', 'health', 'fertility', 'sexuality',
           'disallow_random_traits']
FAITH_KEYS = ('rite', 'faith', 'religion')
NUMERIC = {'diplomacy', 'martial', 'stewardship', 'intrigue', 'learning', 'prowess', 'health', 'fertility'}
SPOUSE_KEYS = ('add_spouse', 'add_matrilineal_spouse')
VALUE_RE = re.compile(r"^[\w\-.']+$")
HEX_RE = re.compile(r'^[0-9a-f]{3,}$')

_full = None
_full_sig = None
_lists = None


# ---------------------------------------------------------------- reading
def _scan():
    """Every character's editable fields, from the same files the editor's Chars model reads."""
    global _full, _full_sig
    sig = (C._sig_dir('history/characters'), C._sig_dir('common/dynasties'), C._sig_dir('common/dynasty_houses'))
    if _full is not None and sig == _full_sig:
        return _full
    out = {}
    children = defaultdict(list)
    spouses = defaultdict(list)
    for p in sorted(C.M._walk(MOD, 'history/characters')):
        r = C.M.rel(p)
        try:
            nodes = pdx.parse(pdx.read(p))
        except Exception:
            continue
        for n in nodes:
            if not (n.key and n.is_block):
                continue
            c = {'id': n.key, 'file': r, 'line': n.line, 'traits': [], 'spouses': [], 'faith_key': None, 'extra': []}
            for f in n.value:
                k = f.key
                if k == 'trait' and not f.is_block:
                    c['traits'].append(f.value)
                elif k in FAITH_KEYS and not f.is_block:
                    c['faith'] = f.value
                    c['faith_key'] = k
                elif k in SCALARS and not f.is_block:
                    c[k] = f.value
                elif k and f.is_block and C.DATE_RE.match(k):
                    for g in f.value:
                        if g.key == 'birth' and 'birth' not in c:
                            c['birth'] = k
                        elif g.key == 'death' and 'death' not in c:
                            c['death'] = k
                            if g.is_block:
                                c['death_reason'] = next((x.value for x in g.value if x.key == 'death_reason'), None)
                        elif g.key in SPOUSE_KEYS and not g.is_block:
                            c['spouses'].append({'id': g.value, 'date': k, 'kind': g.key})
                        elif g.key not in ('birth', 'death'):
                            c['extra'].append(f'{k}: {g.key}')
                elif k:
                    c['extra'].append(k)
            out[n.key] = c
            for par in ('father', 'mother'):
                if c.get(par):
                    children[c[par]].append(n.key)
            for s in c['spouses']:
                spouses[s['id']].append({'id': n.key, 'date': s['date'], 'kind': s['kind']})
    for cid, c in out.items():
        c['children'] = children.get(cid, [])
        c['spouse_of'] = spouses.get(cid, [])
    _full, _full_sig = out, sig
    return out


def _blocks(sub, roots=(MOD, GAME)):
    keys = set()
    for root in roots:
        d = os.path.join(root, sub)
        if not os.path.isdir(d):
            continue
        for dp, _dn, fs in os.walk(d):
            for f in fs:
                if not f.endswith('.txt'):
                    continue
                try:
                    for n in pdx.parse(pdx.read(os.path.join(dp, f))):
                        if n.key and n.is_block and not n.key.startswith('@'):
                            keys.add(n.key)
                except Exception:
                    pass
    return keys


def lists():
    """Keys for the form's suggestions and checks: cultures, faiths and rites, traits, nicknames, dynasties, houses."""
    global _lists
    if _lists is not None:
        return _lists
    # 1.21 (By God Alone): faiths are top-level blocks in faith_types, and rites in rite_types
    faiths = _blocks('common/religion/faith_types') | _blocks('common/religion/religions')
    rites = _blocks('common/religion/rite_types')
    ch = C.chars()
    houses = {}
    for p in C.M._walk(MOD, 'common/dynasty_houses'):
        try:
            for n in pdx.parse(pdx.read(p)):
                if n.key and n.is_block:
                    houses[n.key] = next((x.value for x in n.value if x.key == 'dynasty' and not x.is_block), None)
        except Exception:
            pass
    _lists = {'cultures': sorted(_blocks('common/culture/cultures')), 'faiths': sorted(faiths), 'rites': sorted(rites),
              'traits': sorted(_blocks('common/traits')), 'nicknames': sorted(_blocks('common/nicknames')),
              'dynasties': sorted(k for k in ch.dyn), 'houses': houses,
              'emblems': sorted(f for root in (MOD, GAME) for f in (os.listdir(os.path.join(root, 'gfx/coat_of_arms/colored_emblems'))
                                if os.path.isdir(os.path.join(root, 'gfx/coat_of_arms/colored_emblems')) else []) if f.endswith('.dds'))}
    return _lists


def reload():
    global _full, _lists
    _full, _lists = None, None


def _brief(cid, date=None):
    ch = C.chars()
    if cid in ch.c:
        return ch.brief(cid, date)
    return {'id': cid, 'name': None, 'status': 'missing'}


def full_char(cid, date=None):
    F = _scan()
    c = F.get(cid)
    base = C.character_detail(cid, date)
    if not c:
        return base
    ch = C.chars()
    out = dict(base)
    out['fields'] = {k: c.get(k) for k in SCALARS}
    out['fields']['faith'] = c.get('faith')
    out['faith_key'] = c.get('faith_key') or 'rite'
    out['traits'] = c['traits']
    out['birth'] = c.get('birth')
    out['death'] = c.get('death')
    out['death_reason'] = c.get('death_reason')
    out['spouses'] = [dict(s, **{'name': ch.label(s['id']) or s['id'], 'here': True}) for s in c['spouses']] + \
                     [dict(s, **{'name': ch.label(s['id']) or s['id'], 'here': False}) for s in c['spouse_of']]
    out['children'] = sorted(({'id': k, 'name': ch.label(k) or k, 'birth': F[k].get('birth')} for k in c['children']),
                             key=lambda x: C.pdate(x['birth']) if x['birth'] else (99999, 0, 0))
    for par in ('father', 'mother'):
        if c.get(par):
            out[par + '_brief'] = _brief(c[par], date)
    out['house_dynasty'] = lists()['houses'].get(c.get('dynasty_house')) if c.get('dynasty_house') else None
    out['house_name'] = ch.dyn.get(c.get('dynasty_house')) if c.get('dynasty_house') else None
    out['extra'] = c['extra']
    out['tree'] = family_tree(cid)
    return out


def family_tree(cid, up=2, down=2):
    """Ancestors up to `up` generations and descendants down to `down`, as nested dicts."""
    F, ch = _scan(), C.chars()

    def node(k):
        c = F.get(k, {})
        return {'id': k, 'name': ch.label(k) or k, 'birth': c.get('birth'), 'death': c.get('death'),
                'female': (ch.c.get(k) or {}).get('female', False), 'exists': k in F}

    def anc(k, n):
        d = node(k)
        if n > 0 and k in F:
            d['parents'] = [anc(F[k][p], n - 1) for p in ('father', 'mother') if F[k].get(p)]
        return d

    def desc(k, n):
        d = node(k)
        if n > 0 and k in F:
            d['children'] = [desc(x, n - 1) for x in sorted(F[k]['children'], key=lambda x: C.pdate(F[x]['birth']) if F.get(x, {}).get('birth') else (99999, 0, 0))]
        return d

    return {'up': anc(cid, up), 'down': desc(cid, down)}


def suggest_file(father=None, mother=None, dynasty=None, culture=None):
    """The file a new character belongs in: a parent's file, else where the dynasty lives, else the culture."""
    F = _scan()
    for par in (father, mother):
        if par and par in F:
            return F[par]['file'], f'file of {par}'
    if dynasty:
        v = Counter(c['file'] for c in F.values() if c.get('dynasty') == dynasty)
        if v:
            return v.most_common(1)[0][0], f'most of dynasty {dynasty} is there'
    if culture:
        v = Counter(c['file'] for c in F.values() if c.get('culture') == culture)
        if v:
            return v.most_common(1)[0][0], f'most {culture} characters are there'
    return NEW_CHAR_FILE, 'the editor\'s own file'


def char_files():
    return sorted({c['file'] for c in _scan().values()} | {NEW_CHAR_FILE})


def search_dynasties(q, limit=30):
    q = (q or '').strip().lower()
    ch = C.chars()
    houses = lists()['houses']
    res = []
    for k, nm in ch.dyn.items():
        if not q or q in k.lower() or q in (nm or '').lower():
            res.append({'key': k, 'name': nm, 'house': k in houses, 'dynasty': houses.get(k)})
        if len(res) >= limit:
            break
    return res


# ---------------------------------------------------------------- text edits inside one character block
def _block(text, cid):
    bl = C.find_blocks(text, cid)
    if len(bl) != 1:
        raise ValueError(f'{cid}: {len(bl)} blocks in this file')
    return bl[0]


def _top(blk, key):
    return [x for x in blk.val if x.key == key and not x.block]


def _drop_line(text, node):
    ls, le = C._ls(text, node.kpos), C._le(text, node.vend)
    after = text[node.vend:le].strip()
    if not text[ls:node.kpos].strip() and (not after or after.startswith('#')):
        return text[:ls] + text[min(len(text), le + 1):]
    s, e = node.kpos, node.vend
    if e < len(text) and text[e] == ' ':
        e += 1
    return text[:s] + text[e:]


def _insert_top(text, blk, line):
    """A new top-level line: after the last top-level scalar line, else at the start of the block."""
    scal = [x for x in blk.val if x.key and not x.block and not C.DATE_RE.match(x.key)]
    if scal:
        le = C._le(text, scal[-1].vend)
        return text[:le] + '\n\t' + line + text[le:]
    i = blk.vstart + 1
    le = C._le(text, i)
    return text[:le] + '\n\t' + line + text[le:]


def _set_scalar(text, cid, key, value, notes):
    blk = _block(text, cid)
    hits = _top(blk, key)
    if value in (None, ''):
        if not hits:
            return text
        notes.append(f'{cid}: removed {key} = {hits[0].val}')
        for h in reversed(hits):
            text = _drop_line(text, h)
            blk = _block(text, cid)
        return text
    if hits:
        h = hits[0]
        if h.val == value:
            return text
        notes.append(f'{cid}: {key} {h.val} → {value}')
        text = text[:h.vstart] + value + text[h.vend:]
        for extra in reversed(_top(_block(text, cid), key)[1:]):
            text = _drop_line(text, extra)
        return text
    notes.append(f'{cid}: added {key} = {value}')
    return _insert_top(text, blk, f'{key} = {value}')


def _set_traits(text, cid, traits, notes):
    blk = _block(text, cid)
    old = [x.val for x in _top(blk, 'trait')]
    if old == traits:
        return text
    hits = _top(blk, 'trait')
    anchor = None
    if hits:
        ls = C._ls(text, hits[0].kpos)
        anchor = ls
    for h in reversed(hits):
        text = _drop_line(text, h)
    block_text = ''.join(f'\ttrait = {t}\n' for t in traits)
    if anchor is not None:
        text = text[:anchor] + block_text + text[anchor:]
    elif traits:
        text = _insert_top(text, _block(text, cid), '\n\t'.join(f'trait = {t}' for t in traits))
    notes.append(f'{cid}: traits {", ".join(old) or "none"} → {", ".join(traits) or "none"}')
    return text


def _entries(blk):
    return [e for e in blk.val if e.key and C.DATE_RE.match(e.key) and e.block]


def _add_to_entry(text, cid, date, line):
    """Add `line` inside the dated entry `date` (made if missing), in date order."""
    blk = _block(text, cid)
    d = C.pdate(date)
    same = [e for e in _entries(blk) if pdx.as_date(e.key) == d]
    if same:
        e = same[-1]
        close = e.vend - 1
        if '\n' not in text[e.vstart:close]:
            inner = text[e.vstart + 1:close].strip()
            new = '{\n' + (f'\t\t{inner}\n' if inner else '') + f'\t\t{line}\n\t}}'
            return text[:e.vstart] + new + text[e.vend:]
        cls = C._ls(text, close)
        return text[:cls] + f'\t\t{line}\n' + text[cls:]
    entry = f'\t{C.dstr(d)} = {{\n\t\t{line}\n\t}}\n'
    later = [e for e in _entries(blk) if pdx.as_date(e.key) > d]
    if later:
        pos = C._ls(text, later[0].kpos)
        return text[:pos] + entry + text[pos:]
    close = blk.vend - 1
    cls = C._ls(text, close)
    if not text[cls:close].strip():
        return text[:cls] + entry + text[cls:]
    return text[:close] + '\n' + entry + text[close:]


def _remove_from_entries(text, cid, key, value=None, date=None):
    """Remove `key` (= value) from dated entries (only `date` if given); an emptied entry goes too.
    Returns (text, the removed line's text or None)."""
    blk = _block(text, cid)
    for e in _entries(blk):
        if date and pdx.as_date(e.key) != C.pdate(date):
            continue
        hits = [g for g in e.val if g.key == key and (value is None or (not g.block and g.val == value))]
        if not hits:
            continue
        g = hits[0]
        removed = text[g.kpos:g.vend]
        if len(e.val) == 1:
            return _drop_line(text, e), removed
        return _drop_line(text, g), removed
    return text, None


def _set_life(text, cid, kind, date, notes, reason=None):
    """Move or set the birth / death date. A death keeps its block (death_reason...) when it moves."""
    blk = _block(text, cid)
    cur = None
    for e in _entries(blk):
        if any(g.key == kind for g in e.val):
            cur = e.key
            break
    if (cur and date and C.pdate(cur) == C.pdate(date)) or (not cur and not date):
        if kind == 'death' and cur and reason is not None:
            text, old = _remove_from_entries(text, cid, 'death', None, cur)
            line = f'death = {{ death_reason = {reason} }}' if reason else 'death = yes'
            if (old or '').replace(' ', '') != line.replace(' ', ''):
                notes.append(f'{cid}: death reason → {reason or "none"}')
            return _add_to_entry(text, cid, cur, line)
        return text
    old_line = None
    if cur:
        text, old_line = _remove_from_entries(text, cid, kind, None, cur)
    if date:
        if kind == 'birth':
            line = 'birth = yes'
        elif reason is not None:
            line = f'death = {{ death_reason = {reason} }}' if reason else 'death = yes'
        else:
            line = old_line or 'death = yes'
            line = ' '.join(line.split())
        text = _add_to_entry(text, cid, date, line)
    notes.append(f'{cid}: {kind} {cur or "none"} → {date or "none"}')
    return text


def _set_spouses(text, cid, spouses, notes):
    blk = _block(text, cid)
    old = []
    for e in _entries(blk):
        for g in e.val:
            if g.key in SPOUSE_KEYS and not g.block:
                old.append((g.val, C.dstr(pdx.as_date(e.key)), g.key))
    new = [(s['id'], C.dstr(C.pdate(s['date'])), s.get('kind') or 'add_spouse') for s in spouses]
    for o in old:
        if o not in new:
            text, _r = _remove_from_entries(text, cid, o[2], o[0], o[1])
            notes.append(f'{cid}: removed {o[2]} = {o[0]} at {o[1]}')
    for s in new:
        if s not in old:
            text = _add_to_entry(text, cid, s[1], f'{s[2]} = {s[0]}')
            notes.append(f'{cid}: {s[2]} = {s[0]} at {s[1]}')
    return text


def char_block_text(p):
    """A new character block from the create form."""
    lines = [f"{p['id']} = {{" + (f" # {p['note']}" if p.get('note') else '')]
    lines.append(f"\tname = {p['name']}")
    if p.get('female'):
        lines.append('\tfemale = yes')
    for k in ('dynasty', 'dynasty_house'):
        if p.get(k):
            lines.append(f'\t{k} = {p[k]}')
    if p.get('faith'):
        lines.append(f"\t{p.get('faith_key') or 'rite'} = {p['faith']}")
    if p.get('culture'):
        lines.append(f"\tculture = {p['culture']}")
    for k in ('father', 'mother', 'give_nickname', 'diplomacy', 'martial', 'stewardship', 'intrigue', 'learning', 'prowess',
              'health', 'fertility', 'sexuality', 'disallow_random_traits'):
        if p.get(k) not in (None, ''):
            lines.append(f'\t{k} = {p[k]}')
    for t in p.get('traits') or []:
        lines.append(f'\ttrait = {t}')
    events = defaultdict(list)
    if p.get('birth'):
        events[C.pdate(p['birth'])].append('birth = yes')
    for s in p.get('spouses') or []:
        events[C.pdate(s['date'])].append(f"{s.get('kind') or 'add_spouse'} = {s['id']}")
    if p.get('death'):
        events[C.pdate(p['death'])].append(f"death = {{ death_reason = {p['death_reason']} }}" if p.get('death_reason') else 'death = yes')
    for d in sorted(events):
        lines.append(f'\t{C.dstr(d)} = {{')
        lines += [f'\t\t{x}' for x in events[d]]
        lines.append('\t}')
    lines.append('}')
    return '\n'.join(lines) + '\n'


# ---------------------------------------------------------------- checks
def _check_fields(cid, p, warnings, errors, new_chars, new_dyns):
    L, F = lists(), _scan()
    known = set(F) | set(new_chars)
    for k in ('father', 'mother'):
        v = p.get(k)
        if v and v not in known:
            errors.append(f'{cid}: {k} {v} is no character')
        if v and v == cid:
            errors.append(f'{cid}: can\'t be their own {k}')
    for s in p.get('spouses') or []:
        if s['id'] not in known:
            errors.append(f"{cid}: spouse {s['id']} is no character")
        if not C.DATE_RE.match(str(s.get('date', ''))):
            errors.append(f"{cid}: spouse {s['id']} has no date")
    for k in ('dynasty', 'dynasty_house'):
        v = p.get(k)
        if v and v not in L['dynasties'] and v not in new_dyns and v not in L['houses']:
            errors.append(f'{cid}: no {k.replace("_", " ")} {v}')
    if p.get('culture') and p['culture'] not in L['cultures']:
        warnings.append(f"{cid}: culture {p['culture']} not found")
    if p.get('faith') and p['faith'] not in L['faiths'] and p['faith'] not in L['rites']:
        warnings.append(f"{cid}: faith/rite {p['faith']} not found")
    for t in p.get('traits') or []:
        if t not in L['traits']:
            warnings.append(f'{cid}: trait {t} not found')
    if p.get('give_nickname') and p['give_nickname'] not in L['nicknames']:
        warnings.append(f"{cid}: nickname {p['give_nickname']} not found")
    for k in NUMERIC:
        v = p.get(k)
        if v not in (None, '') and not re.match(r'^-?\d+$', str(v)):
            errors.append(f'{cid}: {k} must be a whole number')
    for k in ('birth', 'death'):
        v = p.get(k)
        if v and not C.DATE_RE.match(v):
            errors.append(f'{cid}: {k} date {v} is not Y.M.D')
    if p.get('birth') and p.get('death') and C.pdate(p['death']) < C.pdate(p['birth']):
        errors.append(f'{cid}: dies before being born')
    for k, v in p.items():
        if k in SCALARS and v not in (None, '') and k != 'name' and not VALUE_RE.match(str(v)):
            errors.append(f'{cid}: {k} value {v!r} has characters history can\'t hold')
    for par in ('father', 'mother'):
        v = p.get(par)
        if v and v in F and p.get('birth') and F[v].get('birth') and C.pdate(F[v]['birth']) >= C.pdate(p['birth']):
            warnings.append(f'{cid}: born before (or with) their {par} {v}')


def _name_value(v):
    v = str(v).strip()
    return v if VALUE_RE.match(v) else '"' + v.replace('"', "'") + '"'


# ---------------------------------------------------------------- plan ops
def plan_op(op, get, notes, warnings, errors, new_chars, new_dyns):
    kind = op['op']
    if kind == 'dyn_create':
        return _plan_dyn(op, get, notes, warnings, errors, new_dyns)
    F, ch = _scan(), C.chars()
    cid = op['id']
    if kind == 'char_create':
        p = dict(op['fields'])
        p['id'] = cid
        if not C.KEY_RE.match(cid):
            raise ValueError(f'bad character id {cid}')
        if cid in F or cid in ch.c or cid in new_chars:
            raise ValueError(f'character {cid} already exists')
        if not p.get('name'):
            raise ValueError(f'{cid}: no name')
        if not p.get('birth'):
            raise ValueError(f'{cid}: no birth date')
        p['name'] = _name_value(p['name'])
        _check_fields(cid, p, warnings, errors, new_chars, new_dyns)
        rel = op.get('file') or suggest_file(p.get('father'), p.get('mother'), p.get('dynasty'), p.get('culture'))[0]
        if not rel.startswith('history/characters/') or '..' in rel or not rel.endswith('.txt'):
            raise ValueError(f'{rel}: not a file under history/characters')
        f = get(rel)
        if f.get('new') and not f['new_text']:
            f['new_text'] = '# Characters made by the Lux Renata Title History Editor (title_history_editor/).\n\n'
        if f['new_text'] and not f['new_text'].endswith('\n'):
            f['new_text'] += '\n'
        f['new_text'] += ('' if f['new_text'].endswith('\n\n') else '\n') + char_block_text(p)
        new_chars[cid] = p
        notes.append(f"new character {cid} ({p['name']}, born {p['birth']}) in {rel}")
        return
    if kind == 'char_edit':
        c = F.get(cid)
        if not c:
            raise ValueError(f'no character {cid}')
        ch_ = op['changes']
        merged = {k: c.get(k) for k in SCALARS}
        merged.update({'birth': c.get('birth'), 'death': c.get('death'), 'traits': c['traits'], 'spouses': c['spouses']})
        merged.update(ch_)
        _check_fields(cid, merged, warnings, errors, new_chars, new_dyns)
        f = get(c['file'])
        text = f['new_text']
        for k in SCALARS:
            if k not in ch_:
                continue
            v = ch_[k]
            v = None if v in (None, '') else (_name_value(v) if k == 'name' else str(v).strip())
            if k == 'female':
                v = 'yes' if v in ('yes', True, 'true') else None
            if k == 'faith':
                fk = ch_.get('faith_key') or c.get('faith_key') or 'rite'
                for other in FAITH_KEYS:
                    if other != fk:
                        text = _set_scalar(text, cid, other, None, notes)
                text = _set_scalar(text, cid, fk, v, notes)
                continue
            text = _set_scalar(text, cid, k, v, notes)
        if 'traits' in ch_:
            text = _set_traits(text, cid, [t for t in ch_['traits'] if t], notes)
        if 'birth' in ch_:
            if not ch_['birth']:
                raise ValueError(f'{cid}: a character needs a birth date')
            text = _set_life(text, cid, 'birth', ch_['birth'], notes)
        if 'death' in ch_ or 'death_reason' in ch_:
            text = _set_life(text, cid, 'death', ch_.get('death', c.get('death')), notes,
                             reason=ch_.get('death_reason') if 'death_reason' in ch_ else None)
        if 'spouses' in ch_:
            text = _set_spouses(text, cid, ch_['spouses'], notes)
        f['new_text'] = text
        return
    raise ValueError(f'unknown op {kind}')


def _plan_dyn(op, get, notes, warnings, errors, new_dyns):
    key, kind = op['key'], op.get('kind', 'dynasty')
    L = lists()
    if not C.KEY_RE.match(key):
        raise ValueError(f'bad key {key}')
    if key in L['dynasties'] or key in L['houses'] or key in new_dyns:
        raise ValueError(f'{key} already exists')
    name = (op.get('name') or '').strip()
    if not name:
        raise ValueError(f'{key}: no name')
    stem = re.sub(r'^(dynasty_|house_)', '', key)
    loc_key = op.get('loc_key') or ('dynn_' if kind == 'dynasty' else 'house_') + ('' if stem.startswith('lr_') else 'lr_') + stem
    if kind == 'house':
        dyn = op.get('dynasty')
        if not dyn or (dyn not in L['dynasties'] and dyn not in new_dyns):
            raise ValueError(f'{key}: a house needs an existing dynasty')
        rel = op.get('file') or HOUSE_FILE
        body = f'{key} = {{ # title history editor {time.strftime("%Y-%m-%d")}\n\tname = "{loc_key}"\n\tdynasty = {dyn}\n'
    else:
        rel = op.get('file') or DYN_FILE
        body = f'{key} = {{ # title history editor {time.strftime("%Y-%m-%d")}\n\tname = "{loc_key}"\n'
        if op.get('culture'):
            if op['culture'] not in L['cultures']:
                warnings.append(f"{key}: culture {op['culture']} not found")
            body += f"\tculture = {op['culture']}\n"
    if op.get('prefix'):
        body += f"\tprefix = \"{op['prefix']}\"\n"
    body += '}\n'
    if not (rel.startswith('common/dynasties/') or rel.startswith('common/dynasty_houses/')) or '..' in rel:
        raise ValueError(f'{rel}: not a dynasty or house file')
    f = get(rel)
    if f.get('new') and not f['new_text']:
        f['new_text'] = '# Dynasties and houses made by the Lux Renata Title History Editor (title_history_editor/).\n\n'
    if f['new_text'] and not f['new_text'].endswith('\n'):
        f['new_text'] += '\n'
    f['new_text'] += ('' if f['new_text'].endswith('\n\n') else '\n') + body
    lf = get(DYN_LOC)
    if lf.get('new') and not lf['new_text']:
        lf['new_text'] = 'l_english:\n # Dynasties and houses made by the Lux Renata Title History Editor\n'
    if not lf['new_text'].endswith('\n'):
        lf['new_text'] += '\n'
    lf['new_text'] += f' {loc_key}: "{name.replace(chr(34), chr(39))}"\n'
    if op.get('coa'):
        co = op['coa']
        em = co.get('emblem') or 'ce_circle.dds'
        if em not in L['emblems']:
            warnings.append(f'{key}: emblem {em} not found in gfx/coat_of_arms/colored_emblems')
        cf = get(COA_FILE)
        if cf.get('new') and not cf['new_text']:
            cf['new_text'] = '# Placeholder coats of arms made by the Lux Renata Title History Editor.\n\n'
        cf['new_text'] += (f'{key} = {{ # placeholder\n\tpattern = "pattern_solid.dds"\n\tcolor1 = {co.get("color1", "red")}\n'
                           f'\tcolor2 = {co.get("color2", "yellow")}\n\tcolored_emblem = {{\n\t\tcolor1 = {co.get("color2", "yellow")}\n'
                           f'\t\ttexture = "{em}"\n\t\tinstance = {{ scale = {{ 0.8 0.8 }} }}\n\t}}\n}}\n\n')
    new_dyns[key] = kind
    notes.append(f'new {kind} {key} "{name}" in {rel}' + (' with a placeholder coat of arms' if op.get('coa') else ''))

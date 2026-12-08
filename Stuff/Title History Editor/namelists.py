"""Name lists (2026-12-08): read every culture name list LR loads and check them.

What loads: common/culture/name_lists and common/culture/cultures from the mod, plus each base-game file whose file name
the mod doesn't reuse (the mod's replace_path = common/culture is not recursive, so the subfolders still merge).

data() -> {lists, cultures, issues, ...}; list_detail(key); search(q). Read-only: nothing here writes to the mod.
"""
import os
import re
import time
import threading
from collections import Counter, defaultdict
from itertools import combinations

import core as C

M, pdx = C.M, C.pdx
MOD = C.MOD
SUBS = ('common/culture/name_lists', 'common/culture/cultures')
GENDERS = ('male_names', 'female_names')
DYN = ('dynasty_names', 'cadet_dynasty_names')
_lock = threading.RLock()
_cache = {'sig': None, 'data': None, 'chars': None, 'checked': 0}


def _files(sub):
    """Effective files for a folder: mod files, plus base-game files the mod doesn't override by file name."""
    out, seen = [], set()
    for p in sorted(M._walk(MOD, sub)):
        out.append((p, 'mod'))
        seen.add(os.path.relpath(p, os.path.join(MOD, sub)).replace('\\', '/').lower())
    g = M.GAME
    if g and os.path.isdir(os.path.join(g, sub)):
        for p in sorted(M._walk(g, sub)):
            r = os.path.relpath(p, os.path.join(g, sub)).replace('\\', '/').lower()
            if r not in seen:
                out.append((p, 'vanilla'))
    # the game reads a folder's files in file-name order, base game and mod mixed; a key defined twice: the last wins
    out.sort(key=lambda x: os.path.basename(x[0]).lower())
    return out


def _sig():
    s = []
    for sub in SUBS:
        for p, _src in _files(sub):
            try:
                s.append((p, os.path.getmtime(p)))
            except OSError:
                pass
    return hash(tuple(s))


def _rel(p, src):
    if src == 'mod':
        return M.rel(p)
    return 'vanilla:' + os.path.relpath(p, M.GAME).replace('\\', '/')


def _names(nodes, out, line_of):
    """Flatten male/female names: plain values, and weighted groups `10 = { a b }`."""
    for y in nodes:
        if y.is_block:
            _names(y.value, out, line_of)
        elif y.key is None and y.value:
            out.append(y.value)
            line_of.setdefault(y.value, y.line)


def _dyn(nodes, out, line_of, ids=None):
    """Dynasty names: "dynn_X" or { "dynnp_de" "dynn_X" } (prefix + name). ids gets the whole entry, prefix included:
    "Leon" and "de Leon" are different names, so only identical entries count as repeats."""
    ids = [] if ids is None else ids
    for y in nodes:
        if y.is_block:
            parts = [z.value for z in y.value if z.key is None and not z.is_block]
            if parts:
                ids.append(' '.join(parts))
                out.append(parts[-1])
                line_of.setdefault(parts[-1], y.line)
                if len(parts) > 1:
                    out_pre = _dyn.prefixes
                    out_pre.add(parts[0])
        elif y.key is None and y.value:
            ids.append(y.value)
            out.append(y.value)
            line_of.setdefault(y.value, y.line)


_dyn.prefixes = set()


def _dups(seq):
    return sorted(n for n, c in Counter(seq).items() if c > 1)


def _build():
    t0 = time.time()
    m = C.model()
    lists, cultures, defs = {}, {}, defaultdict(list)
    errors = []
    _dyn.prefixes = set()
    for p, src in _files('common/culture/name_lists'):
        try:
            nodes = pdx.parse(pdx.read(p))
        except Exception as e:  # noqa
            errors.append((_rel(p, src), 0, f'could not read: {e}'))
            continue
        for n in nodes:
            if not (n.key and n.is_block) or n.key.startswith('@'):
                continue
            d = {'key': n.key, 'file': _rel(p, src), 'line': n.line, 'src': src, 'lines': {}, 'ids': {g: [] for g in DYN}}
            for g in GENDERS + DYN:
                d[g] = []
            for x in n.value:
                if x.key in GENDERS and x.is_block:
                    _names(x.value, d[x.key], d['lines'])
                elif x.key in DYN and x.is_block:
                    _dyn(x.value, d[x.key], d['lines'], d['ids'][x.key])
            defs[n.key].append((d['file'], d['line']))
            lists[n.key] = d          # a later file wins, as in the game (base game first, then mod order)
    for p, src in _files('common/culture/cultures'):
        try:
            nodes = pdx.parse(pdx.read(p))
        except Exception as e:  # noqa
            errors.append((_rel(p, src), 0, f'could not read: {e}'))
            continue
        for n in nodes:
            if not (n.key and n.is_block) or n.key.startswith('@'):
                continue
            nls = [x.value for x in n.value if x.key == 'name_list' and not x.is_block]
            her = next((x.value for x in n.value if x.key == 'heritage' and not x.is_block), None)
            cultures[n.key] = {'key': n.key, 'name': m.name(n.key) or n.key, 'file': _rel(p, src), 'line': n.line,
                               'src': src, 'lists': nls, 'heritage': her}
    users = defaultdict(list)
    for ck, c in cultures.items():
        for nl in c['lists']:
            users[nl].append(ck)
    for k, d in lists.items():
        d['cultures'] = sorted(users.get(k, []))
        d['dups'] = {g: _dups(d[g]) for g in GENDERS}
        d['dups'].update({g: sorted(i.split()[-1] for i in _dups(d['ids'][g])) for g in DYN})
        d['both'] = sorted(set(d['male_names']) & set(d['female_names']))
        d['sets'] = {g: set(d[g]) for g in GENDERS}
    return {'lists': lists, 'cultures': cultures, 'defs': defs, 'errors': errors, 'users': users,
            'prefixes': set(_dyn.prefixes), 'seconds': round(time.time() - t0, 2)}


def data():
    with _lock:
        now = time.time()
        if _cache['data'] is not None and now - _cache['checked'] < 3:
            return _cache['data']
        _cache['checked'] = now
        s = _sig()
        if s != _cache['sig'] or _cache['data'] is None:
            _cache['data'] = _build()
            _cache['sig'] = s
            _cache['chars'] = None
        return _cache['data']


def _char_check(d):
    """History characters whose name is in none of their culture's name lists (or only in the other gender's)."""
    ch = C.chars()
    key = (id(d), id(ch))
    if _cache['chars'] and _cache['chars'][0] == key:
        return _cache['chars'][1]
    off = defaultdict(list)       # culture -> [(cid, name, why)]
    use = defaultdict(Counter)    # list -> Counter(name) of characters using it
    for cid, c in ch.c.items():
        cu, nm = c.get('culture'), c.get('name')
        if not cu or not nm or cu not in d['cultures']:
            continue
        g, og = ('female_names', 'male_names') if c.get('female') else ('male_names', 'female_names')
        nls = [d['lists'][x] for x in d['cultures'][cu]['lists'] if x in d['lists']]
        if not nls:
            continue
        hit = [x for x in nls if nm in x['sets'][g]]
        for x in hit:
            use[x['key']][nm] += 1
        if hit:
            continue
        why = 'other gender' if any(nm in x['sets'][og] for x in nls) else 'not in list'
        off[cu].append((cid, nm, why, c['file'], c['line']))
    res = (off, use)
    _cache['chars'] = (key, res)
    return res


def _chk(title, severity, help_, items, limit=300):
    return {'title': title, 'severity': severity, 'help': help_, 'count': len(items), 'items': items[:limit]}


def issues(d=None):
    d = d or data()
    m = C.model()
    L, Cu = d['lists'], d['cultures']
    out = []
    it = []
    for ck, c in sorted(Cu.items()):
        for nl in c['lists']:
            if nl not in L:
                it.append({'msg': f'{ck} uses {nl}, which no file defines', 'culture': ck, 'file': c['file'], 'line': c['line']})
    out.append(_chk('Cultures using a name list that doesn\'t exist', 'error',
                    'The culture names a name_list key no loaded file defines: its characters get no names.', it))
    it = [{'msg': f'{ck} has no name_list', 'culture': ck, 'file': c['file'], 'line': c['line']}
          for ck, c in sorted(Cu.items()) if not c['lists']]
    out.append(_chk('Cultures with no name list', 'error', 'Every culture needs at least one name_list.', it))
    it = []
    for k, locs in sorted(d['defs'].items()):
        if len(locs) > 1:
            it.append({'msg': f'{k} is defined {len(locs)} times: ' + '; '.join(f'{f}:{l}' for f, l in locs) + ' (the last one wins)',
                       'list': k, 'file': locs[-1][0], 'line': locs[-1][1]})
    out.append(_chk('Name lists defined twice', 'error', 'The same name list key in two places; only one is used.', it))
    it = []
    for k, x in sorted(L.items()):
        for g, lab in (('male_names', 'male'), ('female_names', 'female')):
            if not x[g]:
                it.append({'msg': f'{k} has no {lab} names', 'list': k, 'file': x['file'], 'line': x['line']})
    out.append(_chk('Name lists missing male or female names', 'error', 'A list with no male or no female names leaves those characters nameless.', it))
    it = []
    for k, x in sorted(L.items()):
        for g, lab in (('male_names', 'male'), ('female_names', 'female'), ('dynasty_names', 'dynasty'), ('cadet_dynasty_names', 'cadet dynasty')):
            if x['dups'][g]:
                it.append({'msg': f'{k}: {len(x["dups"][g])} {lab} names twice: ' + ', '.join(x['dups'][g][:20]) + ('…' if len(x['dups'][g]) > 20 else ''),
                           'list': k, 'file': x['file'], 'line': x['lines'].get(x['dups'][g][0], x['line'])})
    out.append(_chk('Names listed twice in one list', 'warning',
                    'Harmless in game but makes that name more likely; usually a copy-paste slip.', it))
    it = [{'msg': f'{k}: {len(x["both"])} names are both male and female: ' + ', '.join(x['both'][:20]) + ('…' if len(x['both']) > 20 else ''),
           'list': k, 'file': x['file'], 'line': x['lines'].get(x['both'][0], x['line'])}
          for k, x in sorted(L.items()) if x['both']]
    out.append(_chk('Names in both the male and female list', 'warning', 'Sometimes intended (unisex names); check the rest.', it))
    it = []
    for k, x in sorted(L.items()):
        miss = sorted({n for g in DYN for n in x[g] if n not in m.loc})
        if miss:
            it.append({'msg': f'{k}: {len(miss)} dynasty names without localisation: ' + ', '.join(miss[:15]) + ('…' if len(miss) > 15 else ''),
                       'list': k, 'file': x['file'], 'line': x['lines'].get(miss[0], x['line'])})
    miss_p = sorted(p for p in d['prefixes'] if p not in m.loc)
    if miss_p:
        it.append({'msg': 'dynasty prefixes without localisation: ' + ', '.join(miss_p)})
    out.append(_chk('Dynasty names with no localisation', 'warning', 'dynn_ keys show as raw keys in game without English localisation.', it))
    it = [{'msg': f'{k} ({x["src"]}) is used by no culture', 'list': k, 'file': x['file'], 'line': x['line']}
          for k, x in sorted(L.items()) if not x['cultures']]
    out.append(_chk('Name lists no culture uses', 'warning', 'Loaded but unused: dead weight, or a culture lost its name_list line.', it))
    # near-duplicate lists (12-08): a likely copy shares 80%+ of its first names AND 60%+ of its dynasty names. Related
    # cultures that share first names but keep their own dynasties don't count. Only pairs with a list in LR's own files:
    # the base game shares lists between neighbouring cultures on purpose.
    it = []
    used = [k for k in sorted(L) if L[k]['cultures']]
    given = {k: {('m', n) for n in L[k]['sets']['male_names']} | {('f', n) for n in L[k]['sets']['female_names']} for k in used}
    dyn = {k: {n for g in DYN for n in L[k]['ids'][g]} for k in used}

    def jac(A, B):
        return len(A & B) / len(A | B) if A | B else 1.0
    for a, b in combinations(used, 2):
        if L[a]['src'] != 'mod' and L[b]['src'] != 'mod':
            continue
        if len(given[a]) < 15 or len(given[b]) < 15:
            continue
        jg, jd = jac(given[a], given[b]), jac(dyn[a], dyn[b])
        if jg >= 0.8 and jd >= 0.6:
            it.append({'msg': f'{a} and {b} share {round(jg * 100)}% of their first names and {round(jd * 100)}% of their dynasty names',
                       'list': a, 'other': b, 'pct': round(jg * 100), 'file': L[a]['file'], 'line': L[a]['line']})
    it.sort(key=lambda x: -x['pct'])
    out.append(_chk('Name lists that are nearly the same', 'warning',
                    "Two lists, at least one in LR's own files, sharing 80% or more of their first names and 60% or more of their dynasty "
                    "names: one is probably a copy that was never made distinct. Related cultures that keep their own dynasties don't count.", it))
    it = [{'msg': f'{ck}: culture file comes from the base game ({c["file"]})', 'culture': ck, 'file': c['file'], 'line': c['line']}
          for ck, c in sorted(Cu.items()) if c['src'] == 'vanilla']
    out.append(_chk('Cultures loaded from base-game files', 'warning',
                    'replace_path = common/culture doesn\'t reach subfolders, so base-game culture files the mod doesn\'t override still load.', it))
    off, _use = _char_check(d)
    it = []
    for ck in sorted(off, key=lambda k: -len(off[k])):
        rows = off[ck]
        og = sum(1 for r in rows if r[2] == 'other gender')
        sample = ', '.join(f'{r[1]} ({r[0]})' for r in rows[:8])
        it.append({'msg': f'{ck} ({", ".join(Cu[ck]["lists"])}): {len(rows)} characters' + (f', {og} with a name of the other gender' if og else '') + f': {sample}' + ('…' if len(rows) > 8 else ''),
                   'culture': ck, 'n': len(rows), 'file': rows[0][3], 'line': rows[0][4]})
    out.append(_chk('History characters with names outside their culture\'s lists', 'warning',
                    'Grouped by culture. Often fine for foreign or regnal names; many in one culture can mean the wrong culture or a list missing names.', it))
    for f, l, msg in d['errors']:
        out.insert(0, _chk('Files that could not be read', 'error', msg, [{'msg': msg, 'file': f, 'line': l}]))
    return out


def summary():
    d = data()
    m = C.model()
    lists = [{'key': k, 'src': x['src'], 'file': x['file'], 'line': x['line'], 'male': len(x['male_names']),
              'female': len(x['female_names']), 'dynasty': len(x['dynasty_names']), 'cultures': x['cultures'],
              'dups': sum(len(v) for v in x['dups'].values()), 'both': len(x['both'])} for k, x in sorted(d['lists'].items())]
    cultures = [{'key': k, 'name': c['name'], 'src': c['src'], 'lists': c['lists'], 'heritage': c['heritage'],
                 'heritage_name': m.name(c['heritage']) if c['heritage'] else None, 'file': c['file'], 'line': c['line']}
                for k, c in sorted(d['cultures'].items())]
    return {'lists': lists, 'cultures': cultures, 'issues': issues(d), 'seconds': d['seconds']}


def culture_list_map():
    """culture -> its first name list (for the Name list map mode)."""
    d = data()
    return {k: (c['lists'][0] if c['lists'] else None) for k, c in d['cultures'].items()}


def list_detail(key):
    d = data()
    x = d['lists'].get(key)
    if not x:
        raise KeyError(f'no name list {key}')
    m = C.model()
    _off, use = _char_check(d)
    u = use.get(key, Counter())
    # other lists sharing each name
    where = defaultdict(list)
    for k2, y in d['lists'].items():
        if k2 != key:
            for g in GENDERS:
                for n in y['sets'][g] & x['sets'][g]:
                    where[(g, n)].append(k2)
    out = {'key': key, 'file': x['file'], 'line': x['line'], 'src': x['src'],
           'cultures': [{'key': c, 'name': d['cultures'][c]['name']} for c in x['cultures']], 'groups': {}}
    for g in GENDERS + DYN:
        dup = set(x['dups'][g])
        seen, rows = set(), []
        for n in x[g]:
            if n in seen:
                continue
            seen.add(n)
            disp = m.name(n)
            rows.append({'n': n, 'disp': disp if disp and disp != n else None, 'dup': n in dup,
                         'both': g in GENDERS and n in x['both'], 'chars': u.get(n, 0),
                         'also': sorted(where.get((g, n), []))[:12] if g in GENDERS else None,
                         'line': x['lines'].get(n), 'noloc': g in DYN and n not in m.loc})
        out['groups'][g] = rows
    return out


def search(q, limit=300):
    q = (q or '').strip().lower()
    if len(q) < 2:
        return {'q': q, 'hits': []}
    d = data()
    m = C.model()
    hits = {}
    for k, x in d['lists'].items():
        for g in GENDERS + DYN:
            for n in set(x[g]):
                disp = m.name(n) if g in DYN else None
                if q in n.lower() or (disp and q in disp.lower()):
                    h = hits.setdefault(n, {'n': n, 'disp': disp, 'in': []})
                    h['in'].append({'list': k, 'g': g, 'cultures': x['cultures'], 'line': x['lines'].get(n), 'file': x['file']})
    rows = sorted(hits.values(), key=lambda h: (not h['n'].lower().startswith(q), h['n'].lower()))
    return {'q': q, 'hits': rows[:limit], 'more': max(0, len(rows) - limit)}

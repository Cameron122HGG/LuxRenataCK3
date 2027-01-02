"""Helper of the toolkit for lore texts (crates/core/src/loretext.rs). Reads job.json in the folder given, answers with out.json.
Nothing outside that folder is written.

echo: tool files that hold the wording of a text. The wording is exchanged, and only kept if the file, read as Python or JSON,
      differs in exactly that text. wired: files the game needs besides the text, made by the tools that always make them."""
import ast, contextlib, importlib.util, io, json, os, sys
D = sys.argv[1]
job = json.load(open(os.path.join(D, 'job.json'), encoding='utf-8'))
out = {'echo': [], 'made': {}, 'said': []}


def forms(t):
    """The ways a tool may have written a text down."""
    n, a = t.replace('\\n', '\n'), t.replace('\\n', '\\\\n')
    return [t, a, t.replace("'", "\\'"), a.replace("'", "\\'"), t.replace('"', '\\"'), a.replace('"', '\\"'),
            json.dumps(t)[1:-1], json.dumps(n)[1:-1], json.dumps(t, ensure_ascii=False)[1:-1], n.replace('\n\n', '\n')]


def swap(s, old, new):
    o = old.replace('\\n', '\n')
    s = s.replace(old, new)
    return s.replace(o, new.replace('\\n', '\n')) if o != old else s  # once only: the new words may hold the old ones


def strings(t, kind):
    if kind == '.py':
        return [n.value for n in ast.walk(ast.parse(t)) if isinstance(n, ast.Constant) and isinstance(n.value, str)]
    o = []
    def go(v):
        if isinstance(v, str): o.append(v)
        elif isinstance(v, dict):
            for k, x in v.items(): o.append(k); go(x)
        elif isinstance(v, list):
            for x in v: go(x)
        else: o.append(v)
    go(json.loads(t))
    return o


def change(t, kind, old, new):
    """-> the file with the new wording, or None."""
    for i, a in enumerate(forms(old)):
        if a not in t: continue
        for b in [forms(new)[i]] + forms(new):  # an apostrophe may need a mark now that needed none before
            u = t.replace(a, b)
            if kind in ('.py', '.json'):
                try:
                    if strings(u, kind) == [swap(x, old, new) if isinstance(x, str) else x for x in strings(t, kind)]: return u
                except (SyntaxError, ValueError): pass
            elif b == forms(new)[i]:
                x, y = t.split('\n'), u.split('\n')
                # a table: the same columns in the same lines
                if i == 9 or len(x) == len(y) and all(p.count('|') == q.count('|') or p == q for p, q in zip(x, y)): return u
    return None


for e in job['echo']:
    raw = open(os.path.join(D, e['file']), 'rb').read()
    crlf = b'\r\n' in raw
    t = raw.decode('utf-8').replace('\r\n', '\n')
    left = []
    for old, new in e['texts']:
        u = change(t, e['kind'], old, new)
        if u is None: left.append(old)
        else: t = u
    open(os.path.join(D, e['file']), 'wb').write((t.replace('\n', '\r\n') if crlf else t).encode('utf-8'))
    out['echo'].append({'path': e['path'], 'file': e['file'], 'left': left})


def load(path):
    s = importlib.util.spec_from_file_location('x', path)
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


for w in job['wired']:
    said = io.StringIO()
    m = load(w['tool'])
    with contextlib.redirect_stdout(said):
        try:
            if w['kind'] == 'culture':
                from pathlib import Path
                m.HERE, m.DEV = Path(D) / w['here'], Path(job['mod'])
                for p, s in m.made().items():
                    f = f"made_{len(out['made'])}"
                    open(os.path.join(D, f), 'wb').write(('\ufeff' + s.replace('\n', '\r\n')).encode('utf-8'))
                    out['made'][p] = f
            else:
                rel = os.path.relpath(m.OUT, m.MOD).replace('\\', '/')
                f = f"made_{len(out['made'])}"
                m.MOD, m.LOC, m.OUT = job['mod'], os.path.join(D, w['text']), os.path.join(D, f)
                if hasattr(m, 'REL'): m.REL = os.path.join(job['mod'], 'common', 'religion')
                sys.argv = ['x', '--write']
                m.main()
                out['made'][rel] = f
        except SystemExit as x:
            print('STOP', x)
    out['said'] += [l.strip() for l in said.getvalue().split('\n') if 'skipped' in l or 'cannot show' in l or l.startswith('STOP')]
json.dump(out, open(os.path.join(D, 'out.json'), 'w', encoding='utf-8'), ensure_ascii=False)

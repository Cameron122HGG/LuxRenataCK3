"""Lux Renata Title History Editor: local server (2026-11-22).

    python title_history_editor/server.py [port]      (default 8772; .claude/launch.json "title-history-editor")

Serves index.html and a JSON API over core.py. Reads and writes the live Lux Renata Dev mod folder.
"""
import json
import os
import subprocess
import sys
import threading
import time
import traceback
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import core as C  # noqa: E402

MOD_PARENT = os.path.dirname(C.MOD)
# LR 2026-12-08: the first tiger build and config that exist (the editor can run from the mod's Stuff folder too)
TIGER = next((p for p in (os.path.join(MOD_PARENT, 'ck3tiger', '1.21-LR-build', 'ck3-tiger.exe'),
                          os.path.join(C.MOD, 'tools', '1.21-Tiger LR-build', 'ck3-tiger.exe')) if os.path.isfile(p)),
             os.path.join(MOD_PARENT, 'ck3tiger', '1.21-LR-build', 'ck3-tiger.exe'))
TIGER_CONF = next((p for p in (os.path.join(C.WORKSPACE or '', 'tools', 'patch_day', 'ck3-tiger-full.conf'),
                               os.path.join(C.MOD, 'tools', '1.21-Tiger LR-build', 'ck3-tiger.conf'),
                               os.path.join(C.MOD, 'ck3-tiger.conf')) if os.path.isfile(p)), None)
tiger = {'state': 'idle'}


def run_tiger(files):
    tiger.clear()
    tiger.update({'state': 'running', 'started': time.time(), 'files': files})
    try:
        r = subprocess.run([TIGER] + (['--config', TIGER_CONF] if TIGER_CONF else []) + ['--json', 'Lux Renata Dev.mod'], cwd=MOD_PARENT,
                           capture_output=True, timeout=1800)
        out = r.stdout.decode('utf-8', 'replace')
        reports = json.loads(out[out.find('['):]) if '[' in out else []
        counts = {}
        hits = []
        for rep in reports:
            sev = rep.get('severity', '?')
            counts[sev] = counts.get(sev, 0) + 1
            locs = rep.get('locations') or []
            paths = [(l.get('path') or '').replace('\\', '/') for l in locs]
            if any(p.startswith(('history/titles', 'history/characters', 'history/provinces')) for p in paths):
                hits.append({'severity': sev, 'key': rep.get('key'), 'message': rep.get('message'),
                             'where': [f"{l.get('path')}:{l.get('linenr')}" for l in locs][:3]})
        tiger.update({'state': 'done', 'seconds': round(time.time() - tiger['started']), 'counts': counts,
                      'history_reports': hits[:200], 'total': len(reports)})
    except Exception as e:  # noqa
        tiger.update({'state': 'failed', 'error': str(e)})


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def send(self, code, body, ctype='application/json; charset=utf-8'):
        if not isinstance(body, (bytes, bytearray)):
            body = json.dumps(body, ensure_ascii=False).encode('utf-8')
        self.send_response(code)
        self.send_header('Content-Type', ctype)
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Cache-Control', 'no-store')
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        u = urlparse(self.path)
        q = {k: v[-1] for k, v in parse_qs(u.query).items()}
        try:
            p = u.path
            if p in ('/', '/index.html'):
                return self.send(200, open(os.path.join(HERE, 'index.html'), 'rb').read(), 'text/html; charset=utf-8')
            if p == '/api/regions':
                return self.send(200, {'regions': C.region_list(),
                                       'eras': C.eras(), 'tiers': C.tier_names(), 'tier_defaults': C.TIER_DEFAULTS})
            if p == '/api/region':
                meta, _ = C.region_build(q['id'])
                return self.send(200, meta)
            if p == '/api/region.png':
                _meta, png = C.region_build(q['id'])
                return self.send(200, open(png, 'rb').read(), 'image/png')
            if p == '/api/state':  # whatif: comma-separated layout ids (2026-11-24)
                wi = [x for x in q.get('whatif', '').split(',') if x]
                return self.send(200, C.region_state(q['region'], C.pdate(q['date']), wi or None))
            if p == '/api/whatif':  # layouts to try: scripted effects and decisions with set_de_jure_liege_title moves
                return self.send(200, {'layouts': C.whatif_search(q.get('q', ''))})
            if p == '/api/checks':
                return self.send(200, C.run_checks(C.pdate(q['date']) if q.get('date') else (6066, 9, 26)))
            if p == '/api/title':
                return self.send(200, C.title_detail(q['key'], C.pdate(q['date'])))
            if p == '/api/province':   # province history of a county's baronies (provinces_edit.py, 2026-12-05)
                import provinces_edit as PE
                return self.send(200, PE.county_detail(q['county'], C.pdate(q['date'])))
            if p == '/api/provoptions':
                import provinces_edit as PE
                o = PE.options()
                return self.send(200, {'culture': o['culture'], 'rite': o['rite'], 'holding': o['holding']})
            if p == '/api/namelists':   # name lists + checks (namelists.py, 2026-12-08)
                import namelists as NL
                return self.send(200, NL.summary())
            if p == '/api/namelist':
                import namelists as NL
                return self.send(200, NL.list_detail(q['key']))
            if p == '/api/namesearch':
                import namelists as NL
                return self.send(200, NL.search(q.get('q', '')))
            if p == '/api/search/titles':
                return self.send(200, C.search_titles(q.get('q', '')))
            if p == '/api/search/chars':
                return self.send(200, C.search_chars(q.get('q', ''), C.pdate(q['date']) if q.get('date') else None))
            if p == '/api/filler':
                return self.send(200, C.filler_proposal(q['county'], C.pdate(q['date']), q.get('culture') or None,
                                                        q.get('faith') or None, q.get('female') == '1',
                                                        q.get('name') or None, q.get('seed')))
            if p == '/api/georegions':
                return self.send(200, C.geo_list())
            if p == '/api/setinfo':
                return self.send(200, C.set_create_info(q['set']))
            if p == '/api/sets':
                return self.send(200, C.collection_list()['collections'])
            if p == '/api/collections':
                return self.send(200, C.collection_list())
            if p == '/api/setcreate/options':   # set creator: heritages, cultures, faiths, religions
                return self.send(200, C.native_options())
            # character editor (chars_edit.py, 2026-11-22)
            if p == '/api/charfull':
                import chars_edit as CE
                return self.send(200, CE.full_char(q['id'], C.pdate(q['date']) if q.get('date') else None))
            if p == '/api/charlists':
                import chars_edit as CE
                return self.send(200, CE.lists())
            if p == '/api/charfile':
                import chars_edit as CE
                f, why = CE.suggest_file(q.get('father') or None, q.get('mother') or None, q.get('dynasty') or None,
                                         q.get('culture') or None)
                return self.send(200, {'file': f, 'why': why, 'files': CE.char_files()})
            # portraits (portraits.py, 2026-11-22): real game images only
            if p == '/api/portrait':
                import portraits as PT
                return self.send(200, PT.info(q['id']))
            if p == '/api/portrait/img':
                import portraits as PT
                data, ct = PT.image(q.get('kind'), q.get('id'), q.get('rel'))
                return self.send(200, data, ct)
            if p == '/api/shots':
                import portraits as PT
                return self.send(200, PT.shots())
            if p == '/api/shot':
                import portraits as PT
                data, _full = PT.shot_image(q['name'], max(120, min(2000, int(q.get('size', 240)))))
                return self.send(200, data, 'image/jpeg')
            if p == '/api/shotsize':
                import portraits as PT
                w, h = PT.shot_size(q['name'])
                return self.send(200, {'w': w, 'h': h})
            if p == '/api/dynasties':
                import chars_edit as CE
                return self.send(200, CE.search_dynasties(q.get('q', '')))
            if p == '/api/character':
                return self.send(200, C.character_detail(q['id'], C.pdate(q['date']) if q.get('date') else None))
            if p == '/api/tracked':
                ids = [x for x in q.get('ids', '').split(',') if x]
                return self.send(200, C.characters_holding(ids, C.pdate(q['date'])))
            if p == '/api/notes':
                return self.send(200, C.notes_list())
            if p == '/api/check/base':
                return self.send(200, C.base_check())
            if p == '/api/registry':
                return self.send(200, C.registry())
            if p == '/api/setscout':
                return self.send(200, C.set_scout(q['set'], q['region'], C.pdate(q['date'])))
            if p == '/api/undo':
                return self.send(200, C.undo_info() or {})
            if p == '/api/health':  # 2026-11-24: brace problems / unparseable files the model skipped or tolerated
                return self.send(200, {'parse_errors': [{'file': f, 'line': l, 'message': msg} for f, l, msg in C.parse_errors()]})
            if p == '/api/tiger':
                return self.send(200, tiger)
            if p == '/api/paths':   # 2026-12-08: this user's CK3 game and mod folders (Folders dialog)
                return self.send(200, {**C.M.paths_info(), 'workspace': C.WORKSPACE, 'tiger': TIGER if os.path.isfile(TIGER) else None,
                                       'tiger_conf': TIGER_CONF})
            return self.send(404, {'error': 'not found'})
        except Exception as e:  # noqa
            traceback.print_exc()
            return self.send(400, {'error': str(e)})

    def do_POST(self):
        u = urlparse(self.path)
        try:
            n = int(self.headers.get('Content-Length') or 0)
            body = json.loads(self.rfile.read(n) or b'{}')
            if u.path == '/api/paths':   # save Folders choices; '' = back to the automatic search; used after a restart
                g, m = body.get('game'), body.get('mod')
                bad = []
                if g and not C.M._is_game(C.M._norm(g.strip().strip('"'))):
                    bad.append('That game folder has no common/landed_titles: pick the "game" folder inside Crusader Kings III.')
                if m and not C.M._is_mod(C.M._norm(m.strip().strip('"'))):
                    bad.append('That mod folder has no descriptor.mod and common folder.')
                if bad:
                    return self.send(400, {'error': ' '.join(bad)})
                return self.send(200, {'saved': C.M.save_paths(g, m)})
            if u.path == '/api/preview':
                pl = C.plan(body.get('ops', []), body.get('files'))
                pl.pop('_files', None)
                return self.send(200, pl)
            if u.path == '/api/notes':
                return self.send(200, C.notes_change(body))
            if u.path == '/api/openurl':
                return self.send(200, C.open_url(body.get('url', '')))
            if u.path == '/api/copy':
                return self.send(200, C.copy_to_clipboard(body.get('text', '')))
            if u.path == '/api/undo':
                return self.send(200, C.undo_last())
            if u.path == '/api/reload':
                return self.send(200, C.reload_all())
            if u.path == '/api/open':
                return self.send(200, C.open_in_editor(body['file'], body.get('line', 1)))
            if u.path == '/api/export':
                return self.send(200, C.save_export(body.get('name', 'export'), body['data'], body.get('kind', 'csv')))
            if u.path == '/api/exports/open':
                return self.send(200, C.open_exports())
            if u.path == '/api/tiers':
                return self.send(200, C.save_tier_names(body.get('tiers', {})))
            if u.path == '/api/portrait/save':
                import portraits as PT
                return self.send(200, PT.save(body['id'], body['name'], body['box']))
            if u.path == '/api/portrait/remove':
                import portraits as PT
                return self.send(200, PT.remove(body['id']))
            if u.path == '/api/apply':
                res = C.apply(body.get('ops', []), body.get('hashes', {}), body.get('files'))
                return self.send(200, res)
            if u.path == '/api/tiger':
                if tiger.get('state') == 'running':
                    return self.send(200, tiger)
                if not os.path.exists(TIGER):
                    return self.send(400, {'error': f'tiger not found at {TIGER}'})
                threading.Thread(target=run_tiger, args=(body.get('files', []),), daemon=True).start()
                time.sleep(0.2)
                return self.send(200, tiger)
            return self.send(404, {'error': 'not found'})
        except Exception as e:  # noqa
            traceback.print_exc()
            return self.send(400, {'error': str(e)})


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8772
    C.THROTTLE = 3  # a page makes many calls; scripts keep 0 (check every call)
    print('loading the mod...', flush=True)
    C.model()
    C.chars()
    srv = ThreadingHTTPServer(('127.0.0.1', port), H)
    print(f'Title History Editor on http://localhost:{port}', flush=True)
    srv.serve_forever()


if __name__ == '__main__':
    main()

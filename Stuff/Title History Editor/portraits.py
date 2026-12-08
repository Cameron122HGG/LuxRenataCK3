"""Character portraits for the Title History Editor (LR 2026-11-22, user: real in-game portraits).

Real CK3 portraits are rendered by the game, so this shows images the game has made:
- assigned portraits: title_history_editor/portraits/<character id>.png, made here by cropping a game screenshot
  or a Barbershop render (Documents/Paradox Interactive/Crusader Kings III/screenshots and screenshots/barbershop);
- bookmark portraits: gfx/interface/bookmarks/<bookmark>_<character name>.dds of every bookmark character, matched
  by history_id (commented-out bookmarks included).
Nothing here writes to the mod; portraits live in the editor folder.
"""
import io
import os
import re
import shutil
import time

import core as C
import pdx

HERE = os.path.dirname(os.path.abspath(__file__))
OWN = os.path.join(HERE, 'portraits')
CACHE = os.path.join(HERE, 'cache', 'portraits')
SHOTS = os.path.join(os.path.dirname(os.path.dirname(C.MOD)), 'screenshots')
IMG_EXT = ('.png', '.jpg', '.jpeg', '.webp', '.bmp', '.dds')

_bm = None
_bm_sig = None


def _pil():
    from PIL import Image
    return Image


def bookmark_portraits():
    """history_id -> [(bookmark, slot name, rel path of the .dds)]"""
    global _bm, _bm_sig
    sig = C._sig_dir('common/bookmarks')
    if _bm is not None and sig == _bm_sig:
        return _bm
    out = {}
    for p in C.M._walk(C.MOD, 'common/bookmarks/bookmarks'):
        try:
            raw = pdx.read(p)
        except Exception:
            continue
        text = '\n'.join(re.sub(r'^\s*#', '', ln) for ln in raw.split('\n'))   # commented bookmarks too
        text = re.sub(r'#[^\n]*', '', text)
        try:
            nodes = pdx.parse(text)
        except Exception:
            continue
        for bm in nodes:
            if not (bm.key and bm.is_block):
                continue
            for ch in bm.value:
                if ch.key != 'character' or not ch.is_block:
                    continue
                name = next((x.value for x in ch.value if x.key == 'name' and not x.is_block), None)
                hid = next((x.value for x in ch.value if x.key == 'history_id' and not x.is_block), None)
                if not (name and hid):
                    continue
                rel = f'gfx/interface/bookmarks/{bm.key}_{name}.dds'
                if os.path.exists(os.path.join(C.MOD, rel)):
                    out.setdefault(hid, []).append((bm.key, name, rel))
    _bm, _bm_sig = out, sig
    return out


def _own_file(cid):
    for ext in ('.png', '.jpg', '.webp'):
        p = os.path.join(OWN, cid + ext)
        if os.path.exists(p):
            return p
    return None


def info(cid):
    src = []
    own = _own_file(cid)
    if own:
        src.append({'kind': 'own', 'label': 'assigned portrait', 'url': f'/api/portrait/img?kind=own&id={cid}&t={int(os.path.getmtime(own))}'})
    for bm, name, rel in bookmark_portraits().get(cid, []):
        src.append({'kind': 'bookmark', 'label': f'bookmark {bm}', 'url': f'/api/portrait/img?kind=bookmark&rel={rel}', 'rel': rel})
    return {'id': cid, 'sources': src, 'shots_dir': SHOTS}


def _png(im, max_side=None):
    if max_side and max(im.size) > max_side:
        im = im.copy()
        im.thumbnail((max_side, max_side))
    b = io.BytesIO()
    im.save(b, 'PNG' if im.mode in ('RGBA', 'LA', 'P') else 'JPEG', quality=88)
    return b.getvalue(), ('image/png' if im.mode in ('RGBA', 'LA', 'P') else 'image/jpeg')


def image(kind, cid=None, rel=None):
    Image = _pil()
    if kind == 'own':
        p = _own_file(cid or '')
        if not p:
            raise ValueError('no assigned portrait')
        return open(p, 'rb').read(), 'image/png' if p.endswith('.png') else 'image/jpeg'
    if kind == 'bookmark':
        if not rel or not rel.startswith('gfx/interface/bookmarks/') or '..' in rel or not rel.endswith('.dds'):
            raise ValueError('bad portrait path')
        src = os.path.join(C.MOD, rel)
        os.makedirs(CACHE, exist_ok=True)
        out = os.path.join(CACHE, os.path.basename(rel)[:-4] + '.png')
        if not os.path.exists(out) or os.path.getmtime(out) < os.path.getmtime(src):
            Image.open(src).convert('RGBA').save(out)
        return open(out, 'rb').read(), 'image/png'
    raise ValueError('unknown portrait kind')


def _shot_path(name):
    if not name or '..' in name or name.startswith(('/', '\\')):
        raise ValueError('bad screenshot name')
    p = os.path.normpath(os.path.join(SHOTS, name))
    if not p.startswith(os.path.normpath(SHOTS)) or not os.path.isfile(p):
        raise ValueError('no such screenshot')
    return p


def shots(limit=40):
    """Newest game screenshots and Barbershop renders."""
    out = []
    for sub in ('barbershop', ''):
        d = os.path.join(SHOTS, sub)
        if not os.path.isdir(d):
            continue
        for f in os.listdir(d):
            p = os.path.join(d, f)
            if os.path.isfile(p) and f.lower().endswith(IMG_EXT):
                out.append({'name': (sub + '/' if sub else '') + f, 'barbershop': bool(sub), 'mtime': os.path.getmtime(p),
                            'when': time.strftime('%Y-%m-%d %H:%M', time.localtime(os.path.getmtime(p)))})
    out.sort(key=lambda x: -x['mtime'])
    return {'dir': SHOTS, 'shots': out[:limit]}


def shot_image(name, size):
    """A screenshot scaled down: `size` = longest side (thumbnails 240, the crop view 1400). Cached."""
    Image = _pil()
    p = _shot_path(name)
    os.makedirs(CACHE, exist_ok=True)
    key = re.sub(r'[^\w.-]', '_', name) + f'_{size}.jpg'
    out = os.path.join(CACHE, key)
    if not os.path.exists(out) or os.path.getmtime(out) < os.path.getmtime(p):
        im = Image.open(p).convert('RGB')
        im.thumbnail((size, size))
        im.save(out, 'JPEG', quality=85)
    with Image.open(p) as im0:
        full = im0.size
    return open(out, 'rb').read(), full


def shot_size(name):
    Image = _pil()
    with Image.open(_shot_path(name)) as im:
        return im.size


def save(cid, name, box):
    """Crop a screenshot (box = x0, y0, x1, y1 in full-size pixels) and keep it as the character's portrait."""
    if not C.KEY_RE.match(cid or ''):
        raise ValueError('bad character id')
    Image = _pil()
    p = _shot_path(name)
    im = Image.open(p).convert('RGBA')
    x0, y0, x1, y1 = [int(round(v)) for v in box]
    x0, x1 = sorted((max(0, x0), min(im.width, x1)))
    y0, y1 = sorted((max(0, y0), min(im.height, y1)))
    if x1 - x0 < 16 or y1 - y0 < 16:
        raise ValueError('the crop is too small')
    im = im.crop((x0, y0, x1, y1))
    if max(im.size) > 900:
        im.thumbnail((900, 900))
    os.makedirs(OWN, exist_ok=True)
    old = _own_file(cid)
    if old:
        _keep(old)
    out = os.path.join(OWN, cid + '.png')
    im.save(out)
    return {'ok': True, 'file': os.path.relpath(out, HERE), 'size': im.size}


def _keep(path):
    d = os.path.join(HERE, 'backups', 'portraits')
    os.makedirs(d, exist_ok=True)
    shutil.move(path, os.path.join(d, time.strftime('%Y%m%d-%H%M%S_') + os.path.basename(path)))


def remove(cid):
    p = _own_file(cid or '')
    if not p:
        return {'ok': False, 'error': 'no assigned portrait'}
    _keep(p)
    return {'ok': True}

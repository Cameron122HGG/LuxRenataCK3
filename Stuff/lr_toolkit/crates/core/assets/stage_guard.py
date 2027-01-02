# Every Python of a staged build starts with this: nothing outside the stage can be written, moved or deleted, and no file of the
# real mod or workspace can be read, or a tool that finds its own way there would build from the wrong one without a word.
import sys,os
_r=os.path.realpath; _ok=[os.path.normcase(_r(p)) for p in (os.environ['LR_STAGE_ROOT'],os.environ.get('TEMP') or '.')]; _gfx=os.path.normcase(os.path.join(_ok[0],'mod','gfx'))
def _check(p):
    if isinstance(p,int) or p is None: return
    p=os.path.normcase(_r(os.fsdecode(p)))
    if p in('nul','\\\\.\\nul'): return
    if not any(p==o or p.startswith(o+os.sep) for o in _ok): raise PermissionError('a staged build may not write '+p)
_real=[os.path.normcase(os.path.abspath(p)) for p in os.environ.get('LR_REAL','').split(';') if p]
def _from(p):
    if isinstance(p,int) or p is None: return
    p=os.path.normcase(os.path.abspath(os.fsdecode(p)))
    if any(p.startswith(o+os.sep) for o in _real): raise PermissionError('a staged build may not read '+p)
def _hook(e,a):
    if e=='open':
        p,m,f=a; _from(p)
        if (isinstance(m,str) and any(c in m for c in 'wax+')) or (m is None and isinstance(f,int) and f&(os.O_WRONLY|os.O_RDWR|os.O_CREAT|os.O_TRUNC)): _check(p)
    elif e in('os.remove','os.rmdir','os.mkdir','os.truncate','shutil.rmtree'): _check(a[0])
    elif e in('os.rename','os.link','os.symlink'): _check(a[0]); _check(a[1])
    elif e in('shutil.copyfile','shutil.move'): _check(a[1])
sys.addaudithook(_hook)
# shutil.copy2 and copytree hand the copying to Windows without a word to the hook above
try:
    import _winapi
    _copy=_winapi.CopyFile2
    def _copyfile2(a,b,*x,**k): _from(a); _check(b); return _copy(a,b,*x,**k)
    _winapi.CopyFile2=_copyfile2
except (ImportError,AttributeError): pass

//! Puts a title set into the mod with the builders that made the others. They know one place only, the mod itself, so they run
//! on copies: one without the set and one with it, side by side. What differs between the two is what the set does; that is
//! shown, and written like every other change. Nothing outside the copies can be touched while they run.
use crate::{
    Project, Set, World, checks,
    parse::{self, Overlay},
    setdraft::{Draft, Stock},
    write::{self, Bytes},
};
use rayon::prelude::*;
use std::{
    io::BufRead,
    path::{Path, PathBuf},
};

/// Folders of the mod the builders read and write. Pictures are linked and cannot be written.
const TEXT: [&str; 6] = ["common", "events", "history", "gui", "localization", "map_data"];
const GAME: &[u8] = b"ck3.exe";
const NO_GAME: &[u8] = b"not_in_a_stage.exe";

#[derive(Default)]
pub struct Built {
    pub files: Vec<Bytes>,
    /// Why it cannot be written.
    pub stops: Vec<String>,
    pub notes: Vec<String>,
    pub new_faults: Vec<checks::Issue>,
    /// What the builders said.
    pub log: String,
}

fn slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string()
}
fn swap(b: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == from[0] && b[i..].starts_with(from) {
            o.extend_from_slice(to);
            i += from.len();
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    o
}
fn has(b: &[u8], x: &[u8]) -> bool {
    b.windows(x.len()).any(|w| w == x)
}

struct Stage {
    root: PathBuf,
    /// Real path and staged path of mod and workspace, in every way a script may write them.
    paths: Vec<(String, String)>,
}

impl Stage {
    fn new(p: &Project, name: &str) -> Result<Stage, String> {
        let root = std::env::temp_dir().join("lr_set_build").join(name);
        let here = slashes(&root);
        let mut paths = Vec::new();
        let said = |s: &str, real: String| if s.is_empty() { real } else { s.to_string() };
        let l = &p.set_wizard;
        for (real, to) in [(said(&l.said_mod, slashes(&p.mod_path)), format!("{here}/mod")), (said(&l.said_workspace, workspace(p)?), format!("{here}/ws"))] {
            paths.push((real.clone(), to.clone()));
            paths.push((real.replace('/', "\\\\"), to.clone()));
            paths.push((real.replace('/', "\\"), to));
        }
        for (i, x) in l.elsewhere.iter().enumerate() {
            let to = format!("{here}/elsewhere_{i}");
            paths.extend([(x.clone(), to.clone()), (x.replace('/', "\\\\"), to.clone()), (x.replace('/', "\\"), to)]);
        }
        let s = Stage { root, paths };
        s.clear()?;
        std::fs::create_dir_all(s.root.join("mod")).map_err(|e| format!("{here}: {e}"))?;
        Ok(s)
    }
    fn clear(&self) -> Result<(), String> {
        // the link to the pictures goes first and by itself, so that nothing behind it is ever in reach of the clearing
        let link = self.root.join("mod/gfx");
        if link.symlink_metadata().is_ok() {
            std::fs::remove_dir(&link).map_err(|e| format!("{}: {e}", link.display()))?;
        }
        if self.root.exists() {
            std::fs::remove_dir_all(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        }
        Ok(())
    }
    /// A script as it runs here.
    fn inward(&self, b: Vec<u8>) -> Vec<u8> {
        let b = self.paths.iter().fold(b, |b, (a, z)| if has(&b, a.as_bytes()) { swap(&b, a.as_bytes(), z.as_bytes()) } else { b });
        if has(&b, GAME) { swap(&b, GAME, NO_GAME) } else { b }
    }
    /// What was made here, as it belongs into the real place.
    fn outward(&self, b: Vec<u8>, script: bool) -> Vec<u8> {
        let b = self.paths.iter().step_by(3).fold(b, |b, (a, z)| {
            if has(&b, z.as_bytes()) { swap(&b, z.as_bytes(), a.as_bytes()) } else { b }
        });
        if script && has(&b, NO_GAME) { swap(&b, NO_GAME, GAME) } else { b }
    }
}

fn workspace(p: &Project) -> Result<String, String> {
    let w = std::path::absolute(&p.workspace).map_err(|e| e.to_string())?;
    let mut o = PathBuf::new();
    for c in w.components() {
        if c == std::path::Component::ParentDir { o.pop(); } else { o.push(c) }
    }
    Ok(slashes(&o))
}

fn is_script(f: &str) -> bool {
    f.ends_with(".py") || f.ends_with(".sh")
}

/// The files of the workspace the builders may need: what Git knows or would take, and the extra ones the project names.
fn tools(p: &Project) -> Result<Vec<String>, String> {
    let l = &p.set_wizard;
    let o = parse::quiet("git").arg("-C").arg(&p.workspace).args(["ls-files", "-z", "-co", "--exclude-standard"]).args(&l.folders).output().map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        return Err(format!("git could not list the tools: {}", String::from_utf8_lossy(&o.stderr)));
    }
    let mut v: Vec<String> = String::from_utf8_lossy(&o.stdout).split('\0').filter(|f| !f.is_empty() && !f.contains("/backups")).map(String::from).collect();
    for x in &l.extra {
        let f = p.data(x);
        v.extend(walkdir::WalkDir::new(&f).into_iter().flatten().filter(|e| e.file_type().is_file()).filter_map(|e| Some(slashes(e.path().strip_prefix(&p.workspace).ok()?))));
    }
    v.retain(|f| !f.is_empty() && p.workspace.join(f).is_file());
    v.sort();
    v.dedup();
    Ok(v)
}

fn copy_all(from: &Path, to: &Path, fs: &[String], change: impl Fn(&str, Vec<u8>) -> Vec<u8> + Sync) -> Result<(), String> {
    let dirs: Set<PathBuf> = fs.iter().filter_map(|f| to.join(f).parent().map(Path::to_path_buf)).collect();
    dirs.iter().try_for_each(|d| std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display())))?;
    fs.par_iter().try_for_each(|f| {
        let b = std::fs::read(from.join(f)).map_err(|e| format!("{f}: {e}"))?;
        std::fs::write(to.join(f), change(f, b)).map_err(|e| format!("{f}: {e}"))
    })
}

fn mod_files(root: &Path) -> Vec<String> {
    TEXT.par_iter().flat_map_iter(|d| walkdir::WalkDir::new(root.join(d)).into_iter().flatten().filter(|e| e.file_type().is_file()).filter_map(|e| Some(slashes(e.path().strip_prefix(root).ok()?))).collect::<Vec<_>>()).collect()
}

/// The shell Git brings along; the one Windows calls bash may be another system altogether.
fn bash() -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Ok("bash".into());
    }
    let o = parse::quiet("git").arg("--exec-path").output().map_err(|e| format!("git: {e}"))?;
    let p = PathBuf::from(String::from_utf8_lossy(&o.stdout).trim());
    p.ancestors().map(|a| a.join("bin/bash.exe")).find(|b| b.is_file()).ok_or("Git's bash.exe was not found.".into())
}

fn run(p: &Project, s: &Stage, say: &(dyn Fn(String) + Sync)) -> Result<String, String> {
    let (root, ws) = (slashes(&s.root), s.root.join("ws"));
    for d in ["before/common", "guard", "backup", "ws/review"] {
        std::fs::create_dir_all(s.root.join(d)).map_err(|e| e.to_string())?;
    }
    std::fs::write(s.root.join("guard/sitecustomize.py"), include_str!("../assets/stage_guard.py")).map_err(|e| e.to_string())?;
    // without it a tool does not take the folder for a mod, and looks for the real one
    std::fs::copy(p.mod_path.join("descriptor.mod"), s.root.join("mod/descriptor.mod")).map_err(|e| format!("descriptor.mod: {e}"))?;
    let all = mod_files(&s.root.join("mod"));
    let b: Vec<String> = all.into_iter().filter(|f| f.starts_with("common/scripted_triggers/") || f.starts_with("common/landed_titles/")).collect();
    copy_all(&s.root.join("mod"), &s.root.join("before"), &b, |_, b| b)?;
    let link = |c: &mut std::process::Command, e: &str| c.output().map_err(|x| format!("{e}: {x}")).and_then(|o| if o.status.success() { Ok(()) } else { Err(format!("{e}: {}", String::from_utf8_lossy(&o.stderr))) });
    let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
    link(parse::quiet("cmd").args(["/C", "mklink", "/J", &win(&s.root.join("mod/gfx")), &win(&p.mod_path.join("gfx"))]), "The pictures could not be linked")?;
    // the builders ask which branch they are on
    link(parse::quiet("git").args(["init", "-q", "-b", Some(write::branch(p)).filter(|b| !b.is_empty()).as_deref().unwrap_or("main")]).arg(s.root.join("mod")), "git init")?;
    let log = std::fs::File::create(s.root.join("log.txt")).map_err(|e| e.to_string())?;
    let mut c = parse::quiet(&bash()?.to_string_lossy())
        .arg(ws.join(&p.set_wizard.run))
        .args([format!("{root}/before"), format!("{root}/backup")])
        .current_dir(&ws)
        .envs([("LR_MOD", format!("{root}/mod")), ("LR_WORKSPACE", format!("{root}/ws")), ("LR_STAGE_ROOT", root.clone()), ("LR_REAL", format!("{};{};{};{}", s.paths[0].0, s.paths[3].0, slashes(&p.mod_path), workspace(p)?)), ("PYTHONPATH", format!("{root}/guard")), ("PYTHONUTF8", "1".into()), ("PYTHONDONTWRITEBYTECODE", "1".into())])
        .env_remove("LR_STAGE")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(log)
        .spawn()
        .map_err(|e| format!("bash: {e}"))?;
    let mut text = String::new();
    for l in std::io::BufReader::new(c.stdout.take().unwrap()).split(b'\n').map_while(Result::ok) {
        let l = String::from_utf8_lossy(&l).trim_end().to_string();
        if let Some(t) = l.strip_prefix("### ") {
            say(t.trim_start_matches(&root).trim_start_matches("/ws/").to_string());
        }
        text += &(l + "\n");
    }
    let ok = c.wait().map_err(|e| e.to_string())?.success();
    text += &std::fs::read_to_string(s.root.join("log.txt")).unwrap_or_default();
    // steps that run side by side cannot stop the script, so their failures are looked for
    let bad: Vec<&str> = text.lines().filter(|l| l.starts_with("FAILED ") || l.contains("a staged build may not")).collect();
    if !ok || !bad.is_empty() {
        let why: Vec<&str> = text.lines().filter(|l| l.contains("Error") || l.starts_with("FAILED")).take(8).collect();
        return Err(format!("A builder failed: {}\n{}", bad.first().unwrap_or(&"the script stopped"), why.join("\n")));
    }
    Ok(text)
}

/// The change from `a` to `b`, laid on what the file is now.
fn merge(dir: &Path, now: &[u8], a: &[u8], b: &[u8]) -> Result<Vec<u8>, String> {
    let f: Vec<PathBuf> = ["now", "a", "b"].iter().map(|n| dir.join(format!("merge_{n}"))).collect();
    for (f, x) in f.iter().zip([now, a, b]) {
        std::fs::write(f, x).map_err(|e| e.to_string())?;
    }
    let o = parse::quiet("git").args(["merge-file", "-p", "-q"]).args(&f).output().map_err(|e| format!("git: {e}"))?;
    if o.status.success() { Ok(o.stdout) } else { Err("somebody changed the same lines in the meantime".into()) }
}

/// Runs everything and works out what would be written. Takes two to three minutes; `say` hears how far it is.
pub fn build(w: &World, stock: &Stock, d: &Draft, say: &(dyn Fn(String) + Sync)) -> Result<Built, String> {
    let p = w.project();
    let l = &p.set_wizard;
    if l.run.is_empty() || l.rows.is_empty() {
        return Err("The project names no builders (set_wizard.run).".into());
    }
    if let Some(n) = d.check(w, stock, None).into_iter().find(|n| n.stop) {
        return Err(n.text);
    }
    say("Copying the mod".into());
    let (a, b) = (Stage::new(p, "plain")?, Stage::new(p, "with")?);
    let fs = tools(p)?;
    let ms = mod_files(&p.mod_path);
    copy_all(&p.mod_path, &a.root.join("mod"), &ms, |_, b| b)?;
    // the second copy is taken from the first: somebody may be working in the mod
    copy_all(&a.root.join("mod"), &b.root.join("mod"), &ms, |_, b| b)?;
    copy_all(&p.workspace, &a.root.join("ws"), &fs, |f, x| if is_script(f) { a.inward(x) } else { x })?;
    copy_all(&p.workspace, &b.root.join("ws"), &fs, |f, x| if is_script(f) { b.inward(x) } else { x })?;
    let row = format!("{}/{}.json", l.rows, d.key);
    let text = serde_json::to_string_pretty(&d.row(w, stock)).map_err(|e| e.to_string())? + "\n";
    crate::project::save(&b.root.join("ws").join(&row), &text)?;
    if !l.version.is_empty() {
        // running saves take new land only with a new version
        let f = b.root.join("ws").join(&l.version);
        let t = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", l.version))?;
        let rx = regex::Regex::new(r"(?m)^VERSION = (\d+)").unwrap();
        let n: u32 = rx.captures(&t).and_then(|c| c[1].parse().ok()).ok_or_else(|| format!("{} names no VERSION", l.version))?;
        std::fs::write(&f, rx.replace(&t, format!("VERSION = {}", n + 1)).as_bytes()).map_err(|e| e.to_string())?;
    }
    let (ra, rb) = std::thread::scope(|t| {
        let x = t.spawn(|| run(p, &a, &|_| {}));
        let y = run(p, &b, say);
        (x.join().unwrap_or_else(|_| Err("The plain copy stopped.".into())), y)
    });
    let log = rb?;
    ra.map_err(|e| format!("The builders fail even without the new set. {e}"))?;
    say("Comparing".into());

    let mut out = Built { log, ..Default::default() };
    let mut mine: Vec<(String, bool)> = mod_files(&b.root.join("mod")).into_iter().map(|f| (f, false)).collect();
    mine.extend(fs.iter().cloned().chain([row]).collect::<std::collections::BTreeSet<_>>().into_iter().map(|f| (f, true)));
    type One = Result<Option<Bytes>, String>;
    let all: Vec<(String, One)> = mine
        .par_iter()
        .map(|(f, ws)| {
            let sub = if *ws { "ws" } else { "mod" };
            let (x, y) = (std::fs::read(a.root.join(sub).join(f)).ok(), std::fs::read(b.root.join(sub).join(f)).ok());
            // most files are alike before any path in them is looked at
            if x == y {
                return (f.clone(), Ok(None));
            }
            let (x, Some(y)) = (x.map(|x| a.outward(x, is_script(f))), y.map(|y| b.outward(y, is_script(f)))) else { return (f.clone(), Err("a builder removed it".into())) };
            if x.as_ref() == Some(&y) {
                return (f.clone(), Ok(None));
            }
            let path = if *ws { format!("{}{f}", write::WORKSPACE) } else { f.clone() };
            let one = || -> One {
                let mut r = Bytes::new(p, path, y.clone())?;
                match (&r.before, &x) {
                    (Some(now), Some(x)) if now != x => {
                        let dir = b.root.join("merge").join(f.replace('/', "_"));
                        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                        r.after = merge(&dir, now, x, &y)?;
                    }
                    (Some(now), None) if *now != y => return Err("the mod has a file of this name already".into()),
                    (None, Some(_)) => return Err("it has gone from the mod in the meantime".into()),
                    _ => {}
                }
                Ok(Some(r).filter(|r| r.before.as_deref() != Some(&r.after)))
            };
            (f.clone(), one())
        })
        .collect();
    for (f, r) in all {
        match r {
            Ok(x) => out.files.extend(x),
            Err(e) => out.stops.push(format!("{f}: {e}")),
        }
    }
    out.files.sort_by(|a, b| a.path.cmp(&b.path));
    judge(w, d, &mut out);
    let _ = a.clear();
    let _ = b.clear();
    Ok(out)
}

/// Reads the mod with the new files in place and looks for what they break.
fn judge(w: &World, d: &Draft, o: &mut Built) {
    let p = w.project();
    let mut over = Overlay::default();
    for f in &o.files {
        let (Ok(t), old) = (String::from_utf8(f.after.clone()), f.before.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default()) else {
            continue;
        };
        if f.path.starts_with(write::WORKSPACE) {
            continue;
        }
        if f.path.ends_with(".txt") || f.path.ends_with(".gui") {
            let (x, y) = (parse::parse(&old).1, parse::parse(&t).1);
            if y.len() > x.len() {
                o.stops.push(format!("{}: {} (line {})", f.path, y[0].1, y[0].0));
            }
        }
        if has(&f.after, b"lr_set_build") {
            o.stops.push(format!("{}: a path of the test copy is left in it", f.path));
        }
        over.insert(f.path.clone(), t);
    }
    let n = World::load_with(p.clone(), &over);
    for k in d.kingdoms.iter().map(|k| d.kingdom_key(&k.key)).chain([d.crown_key()]) {
        if n.title(&k).is_none() {
            o.stops.push(format!("The title {k} was not made."));
        } else if n.text(&k).is_none() {
            o.stops.push(format!("The title {k} has no name in the texts."));
        }
    }
    let (lay, _) = crate::sets::layouts(&n);
    let land = Stock::load(&n);
    for k in &d.kingdoms {
        let want = land.counties(k);
        let got = lay.get(&d.key).and_then(|x| x.get(&3)).and_then(|x| x.get(&d.kingdom_key(&k.key)));
        if got != Some(&want) {
            o.stops.push(format!("{}: the map of the set shows {} counties, the draft has {}.", k.name, got.map_or(0, |g| g.len()), want.len()));
        }
    }
    let key = |i: &checks::Issue| (i.kind, i.key.clone(), i.text.clone(), i.date.clone());
    let all = |w: &World| {
        let mut v = checks::run(w);
        v.extend(crate::sets::issues(w, None));
        v
    };
    let old: Set<_> = all(w).iter().map(key).collect();
    o.new_faults = all(&n).into_iter().filter(|i| !old.contains(&key(i))).collect();
    let (a, b) = o.files.iter().partition::<Vec<&Bytes>, _>(|f| f.before.is_none());
    o.notes.push(format!("{} new files and {} changed ones, {} of them in the workspace.", a.len(), b.len(), o.files.iter().filter(|f| f.path.starts_with(write::WORKSPACE)).count()));
}

/// Writes what was built, with the backup and the undo of every other write.
pub fn apply(p: &Project, d: &Draft, b: &Built) -> Result<write::Record, String> {
    if let Some(s) = b.stops.first() {
        return Err(s.clone());
    }
    write::put(p, b.files.clone(), &format!("title set: {} ({})", d.name, d.key))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swaps() {
        assert_eq!(swap(b"a/b and a/b/c", b"a/b", b"X"), b"X and X/c");
        assert!(has(b"abc", b"bc") && !has(b"abc", b"d"));
    }
    #[test]
    fn merges() {
        let d = std::env::temp_dir().join("lr_merge_test");
        std::fs::create_dir_all(&d).unwrap();
        let a = b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n";
        let m = merge(&d, b"1\r\nmine\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n", a, b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\nnew\r\n").unwrap();
        assert_eq!(m, b"1\r\nmine\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\nnew\r\n");
        assert!(merge(&d, b"1\r\nmine\r\n3\r\n", b"1\r\n2\r\n3\r\n", b"1\r\nnew\r\n3\r\n").is_err());
    }
}

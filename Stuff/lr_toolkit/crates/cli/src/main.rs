//! lrt: the toolkit on the command line. Every command can answer in JSON with --json.
use lrt_core::*;
use serde_json::json;
use std::{path::{Path, PathBuf}, time::Instant};

const HELP: &str = "lrt: Lux Renata toolkit. Only commands with --yes and 'undo' touch the mod.

  lrt audit [check ...]         every standing check in one run; says what is new since the last list of known ones
                                (--mod <folder>: of another copy; --all: the known ones too; --accept: what stands now is known)
  lrt check [kind]              faults in titles, history and characters
  lrt sets [--clones]           title sets: map covered, copies of other titles, what is missing
  lrt state <date> [title]      who rules what; with a title, everything about it
  lrt vanilla                   history that is still the base game's
  lrt gaps <date>               counties nobody holds, by kingdom
  lrt lore [words]              search the lore timeline (--untold for what the mod does not tell)
                                (set aside: marked x; --untold leaves them out)
  lrt lore show <id>            everything about an entry, with the document's own words
  lrt lore set <id> <field> <value>                    change it: year, title, summary, regions, replaces, aside or draft
                                (lists with commas; - empties a field; replaces ? leaves it to the builder)
  lrt lore link <id> <kind> <key>                      a place in the mod that tells it (unlink: takes one away, a found one too)
  lrt lore new <year> <title> <text>                   an entry of its own (--as: its source)
  lrt lore remove <id>          takes an entry out that stands in no document
  lrt lore drop <id | all>      forgets a change that waits
  lrt lore build                the changes that wait, checked and tried on a copy (--write --yes: write them)
                                Without changes it looks through the mod again for what tells the lore.
  lrt text [words]              search the lore texts the game shows (--as kind: only one kind; lrt text kinds lists them)
  lrt text show <key>           a text as it stands, and as the player reads it
  lrt text set <key> <text>     change it, or add one of the first three kinds (@file: from a file; - takes it out)
  lrt text missing <kind>       titles and peoples of the main start that have no text of a kind yet
  lrt text drop <key | all>     forgets a change that waits
  lrt text build                what writing the waiting changes does, in the mod and in the tools (--write --yes: write it)
  lrt ideas                     dates that would make a bookmark
  lrt suggest                   what to do next
  lrt log [file]                the game's error.log, one line for each cause
  lrt tiger [new] [old]         the last tiger report; with two, what changed
  lrt date <date>               a date in every calendar: 6066.1.1, \"1066 AD\", \"44 BC\"
  lrt shift <in> <out> [years]  move the dates of a script file (default: the project's offset)
  lrt bookmark <draft.json>     check a bookmark draft and write its files to drafts/
  lrt character <draft.json>    the same for a character (--add: put it on the list of changes)
  lrt change <title> <date> <field> <value> [note]     put a history change on the list
  lrt person <key> <field> <value> [note]              the same for a character; value - takes the field out
  lrt changes [--clear]         the list, and what writing it would do
  lrt write --yes               back up and write the list into the mod
  lrt writes                    what has been written
  lrt undo [folder]             put the last write back, or the one named
  lrt maps [bookmark ...]       draw the bookmark maps to drafts/bookmark_maps and say what differs from the mod
                                (--draft file: of a draft; --write --yes: put them into the mod)
  lrt place <bookmark> <ruler> <x> <y>                 set a portrait by hand (- instead of x y: let the toolkit choose)
  lrt crop <bookmark> <x0> <y0> <x1>                   set the piece of map by hand, in points of provinces.png (or -)
  lrt portraits                 whose picture every bookmark ruler has
                                (--take: from the game's dump; --faces: the same faces in play;
                                 --stand-in <ruler> [from]: a borrowed one. Each needs --yes to write)
  lrt pictures                  tab and Start button picture of every bookmark, and what is wrong with them
  lrt pictures paintings [words]                       the paintings to choose from
  lrt pictures add <file> <name> <work> <licence> [from]   takes a picture from this computer among them
  lrt pictures set <bookmark> <painting> [down [wide [across]]]
                                cut both from a painting: the middle and the width of the piece, in hundredths of the painting
                                (- instead of a painting: forget how they are made)
  lrt pictures right [bookmark ...]                    cut them in the shape the screen shows, so that nobody looks thin
  lrt pictures build [bookmark ...]                    make them, with a sheet to look at (--write --yes: into the mod)
  lrt newset                    drafts of title sets, and what the library could start one from
  lrt newset from <library id or file>                 a draft from an entry of the library, or from a fan's file (--as key)
  lrt newset check <key>        what is missing, and who could restore its kingdoms (--fill: plain sentences for missing texts)
  lrt newset share <key> <file> a file others can open
  lrt newset build <key>        run the builders on copies and show what they change (--write --yes: into the mod)
  lrt provinces                 what is wrong with the province map, and the painted drafts
  lrt provinces take <picture> [--as name]             a draft from a province picture painted in another program
  lrt provinces name <draft> <number> <b_key> <name> [holding]   names a new barony of a draft
  lrt provinces layer <draft> <picture>                only what changed, as a layer for the Photoshop file
  lrt provinces build <draft>   what writing it changes (--drop-roads: take out roads it cuts; --write --yes: into the mod)
  lrt monad                     is the sealed base up to date with the game
  lrt port <mod> [out]          what another mod needs to run on the base; with out, a converted copy
  lrt tool [name]               list the tools in tools/, or run one (--at date, --csv file)
  lrt export <folder>           everything above as JSON files, to share
  lrt time                      how long loading takes

  --project <name>   a file in projects/ (default lux_renata)      --json   answer in JSON";

fn main() {
    if let Err(e) = run() {
        eprintln!("lrt: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut flag = |n: &str| args.iter().position(|a| a == n).map(|i| args.remove(i)).is_some();
    let (js, clones, untold) = (flag("--json"), flag("--clones"), flag("--untold"));
    let (to_mod, take, faces) = (flag("--write"), flag("--take"), flag("--faces"));
    let (fill, drop_roads) = (flag("--fill"), flag("--drop-roads"));
    let (yes, clear, to_list) = (flag("--yes"), flag("--clear"), flag("--add"));
    let (accept, all_of_it) = (flag("--accept"), flag("--all"));
    let mut opt = |n: &str| args.iter().position(|a| a == n).filter(|i| i + 1 < args.len()).map(|i| (args.remove(i), args.remove(i)).1);
    let (project, csv, at) = (opt("--project"), opt("--csv"), opt("--at"));
    let (draft, lend, out_to) = (opt("--draft"), opt("--stand-in"), opt("--out"));
    let (as_key, other_mod) = (opt("--as"), opt("--mod"));
    let Some(cmd) = args.first().cloned() else {
        println!("{HELP}");
        return Ok(());
    };
    if cmd == "help" || cmd == "--help" || cmd == "-h" {
        println!("{HELP}");
        return Ok(());
    }
    let arg = |i: usize| args.get(i).map(|s| s.as_str());
    let need = |i: usize, what: &str| arg(i).ok_or_else(|| format!("{cmd} needs {what}"));
    let mut p = Project::open(project.as_deref())?;
    if let Some(m) = &other_mod {
        if cmd != "audit" {
            return Err("--mod goes with audit only".into());
        }
        p.mod_path = m.into();
        if !p.mod_path.join("common").is_dir() {
            return Err(format!("No mod at {m}"));
        }
        if accept {
            return Err("What is known is kept for the mod itself, not for its copies.".into());
        }
    }
    let p = p;
    let out = |v: serde_json::Value| println!("{}", serde_json::to_string_pretty(&v).unwrap());
    let date = |s: &str| p.calendar.read(s).ok_or_else(|| format!("'{s}' is not a date. Write 6066.1.1, \"1066 AD\" or \"44 BC\"."));

    // commands that do not need the whole mod
    match cmd.as_str() {
        "date" => {
            let d = date(need(1, "a date")?)?;
            let all = p.calendar.all(d.0);
            if js { out(json!({ "date": d.to_string(), "years": all })) } else { all.iter().for_each(|(a, b)| println!("{a:<18} {b}")) }
            return Ok(());
        }
        "shift" => {
            let (i, o) = (need(1, "a file to read")?, need(2, "a file to write")?);
            if Path::new(o).exists() {
                return Err(format!("{o} exists already"));
            }
            let by: i32 = arg(3).map_or(Ok(p.calendar.offset), |s| s.parse()).map_err(|_| "the years are not a number")?;
            let text = std::fs::read_to_string(i).map_err(|e| format!("{i}: {e}"))?;
            let (t, n) = calendar::shift_script(&text, by, if by > 0 { -4000 } else { p.calendar.offset - 4000 }, if by > 0 { 1999 } else { 9999 });
            project::save(Path::new(o), &t)?;
            println!("{n} dates moved by {by} years");
            return Ok(());
        }
        "log" => {
            let f = arg(1).map(PathBuf::from).unwrap_or(p.logs_path.join("error.log"));
            let (n, g) = errors::read_log(&f)?;
            if js {
                out(json!({ "lines": n, "causes": g }))
            } else {
                println!("{n} messages, {} causes", g.len());
                show(&g, 40);
            }
            return Ok(());
        }
        "tiger" => {
            let runs = errors::tiger_runs(&p);
            let pick = |i: usize| -> Option<PathBuf> { arg(i).map(|s| if Path::new(s).exists() { s.into() } else { p.data(&p.tiger_folder).join(s) }) };
            let new = pick(1).or(runs.first().cloned()).ok_or("no tiger report found")?;
            if let Some(old) = pick(2) {
                let (a, b) = errors::compare_tiger(&old, &new)?;
                if js {
                    out(json!({ "new": a, "gone": b }))
                } else {
                    println!("NEW: {}", a.iter().map(|g| g.count).sum::<usize>());
                    show(&a, 30);
                    println!("\nGONE: {}", b.iter().map(|g| g.count).sum::<usize>());
                    show(&b, 10);
                }
            } else {
                let (n, g) = errors::read_tiger(&new)?;
                if js {
                    out(json!({ "file": new, "reports": n, "causes": g }))
                } else {
                    println!("{}\n{n} reports, {} causes", new.display(), g.len());
                    show(&g, 40);
                }
            }
            return Ok(());
        }
        "change" | "person" => {
            let val = |i: usize| -> Result<Option<String>, String> { need(i, "a value, or - to take the field out").map(|v| Some(v.to_string()).filter(|v| v != "-")) };
            let c = if cmd == "change" {
                let d = date(need(2, "a date")?)?;
                write::Change::Title { title: need(1, "a title")?.into(), date: d.to_string(), field: need(3, "a field")?.into(), value: val(4)?, note: args.get(5..).unwrap_or(&[]).join(" ") }
            } else {
                write::Change::Person { person: need(1, "a character")?.into(), field: need(2, "a field")?.into(), value: val(3)?, note: args.get(4..).unwrap_or(&[]).join(" ") }
            };
            let mut l = write::load_list(&p)?;
            write::add(&mut l, c);
            write::save_list(&p, &l)?;
            println!("{} on the list. 'lrt changes' shows what they would do.", l.len());
            return Ok(());
        }
        "changes" if clear => {
            write::save_list(&p, &[])?;
            println!("The list is empty.");
            return Ok(());
        }
        "writes" => {
            let r = write::records(&p);
            if js { out(json!(r)) } else { r.iter().for_each(|r| println!("{}  {:<34} {} files, {} changes, branch {}{}", r.made, r.folder.file_name().unwrap_or_default().to_string_lossy(), r.files.len(), r.changes.len(), r.branch, if r.undone { "  (undone)".into() } else if r.what.is_empty() { String::new() } else { format!("  {}", r.what) })) }
            return Ok(());
        }
        "undo" => {
            let v = write::records(&p);
            let r = match arg(1) {
                Some(n) => v.iter().find(|r| r.folder.file_name().is_some_and(|f| f == n)),
                None => v.iter().find(|r| !r.undone),
            }
            .ok_or("There is no such write to undo.")?;
            write::undo(&p, r)?;
            println!("{} files are as they were before {}", r.files.len(), r.made);
            return Ok(());
        }
        "monad" => {
            let s = port::status(&p)?;
            if js {
                out(json!(s))
            } else {
                println!("Base game version {}: {:?}", s.version, s.by_state);
                for (n, v) in [("new in the game, not decided", &s.new), ("gone from the game", &s.gone), ("changed by the game since", &s.changed), ("our copy is missing", &s.missing)] {
                    println!("{:>5} {n}", v.len());
                    v.iter().take(12).for_each(|f| println!("        {f}"));
                }
            }
            return Ok(());
        }
        _ => {}
    }

    let t = Instant::now();
    let w = World::load(p.clone());
    let took = t.elapsed().as_secs_f64();
    let map = || map::Raster::load(&w);
    let every = || {
        let mut v = checks::run(&w);
        v.extend(sets::issues(&w, map().ok().as_ref()));
        v
    };
    match cmd.as_str() {
        "time" => {
            for (n, s) in &w.timings {
                println!("{s:>7.3} s  {n}");
            }
            println!("          {} titles, {} characters, {} texts", w.title_ix.len(), w.people.len(), w.loc.len());
            let step = |n: &str, f: &mut dyn FnMut()| {
                let t = Instant::now();
                f();
                println!("{:>7.3} s  {n}", t.elapsed().as_secs_f64());
            };
            step("province map", &mut || drop(map()));
            step("one date (who rules what)", &mut || drop(history::State::at(&w, p.main_start())));
            step("all checks", &mut || drop(checks::run(&w)));
            step("title set report", &mut || drop(sets::report(&w, None)));
            step("base game comparison", &mut || drop(vanilla::report(&w)));
        }
        "check" => {
            let v: Vec<_> = every().into_iter().filter(|i| arg(1).is_none_or(|k| i.kind == k || i.key == k || i.level == k)).collect();
            if js {
                out(json!(v));
            } else if arg(1).is_some() {
                v.iter().for_each(|i| println!("{:<7} {:<18} {} | {} | {} {}", i.level, i.kind, i.key, i.text, i.place, i.date));
                println!("{} found", v.len());
            } else {
                let mut m: std::collections::BTreeMap<(&str, &str), usize> = Default::default();
                v.iter().for_each(|i| *m.entry((i.level, i.kind)).or_default() += 1);
                m.iter().for_each(|((l, k), n)| println!("{l:<8}{n:>6}  {k:<22}{}", checks::about(k)));
                println!("loaded in {took:.2} s");
            }
        }
        "audit" => {
            let rows = audit::run(&w, &args[1..])?;
            if js {
                out(json!(rows));
            } else {
                for r in &rows {
                    let errors = r.new.iter().filter(|i| i.level == "error").count();
                    let state = if r.skipped.is_some() { "-" } else if r.new.is_empty() { "ok" } else if errors > 0 { "ERROR" } else { "look" };
                    let mut more: Vec<String> = vec![];
                    for (n, t) in [(r.new.len(), "new"), (r.known, "known"), (r.gone, "gone"), (r.info, "remarks")] {
                        if n > 0 {
                            more.push(format!("{n} {t}"));
                        }
                    }
                    println!("{state:<6}{:<16}{:>6.2} s  {}{}", r.check, r.seconds, r.about, if more.is_empty() { String::new() } else { format!(": {}", more.join(", ")) });
                    if let Some(e) = &r.skipped {
                        println!("        not run: {e}");
                    }
                }
                for r in rows.iter().filter(|r| !r.new.is_empty()) {
                    println!("\n{}: {}", r.check, r.otherwise);
                    let show = if all_of_it || args.len() > 1 { usize::MAX } else { 8 };
                    for i in r.new.iter().take(show) {
                        println!("  {:<8}{:<20} {} | {} | {} {}", i.level, i.kind, i.key, i.text, i.place, i.date);
                    }
                    if r.new.len() > show {
                        println!("  and {} more: lrt audit {}", r.new.len() - show, r.check);
                    }
                }
                if all_of_it {
                    for r in rows.iter().filter(|r| r.known > 0) {
                        println!("\n{}, known:", r.check);
                        let new: Vec<String> = r.new.iter().map(audit::id).collect();
                        r.ids.iter().filter(|i| !new.contains(i)).for_each(|i| println!("  {i}"));
                    }
                }
                println!("\n{} in {:.1} s", p.mod_path.file_name().unwrap_or_default().to_string_lossy(), t.elapsed().as_secs_f64());
            }
            if accept {
                audit::accept(&p, &rows)?;
                println!("Known from now on: {}", rows.iter().map(|r| r.ids.len()).sum::<usize>());
            } else if rows.iter().any(|r| r.skipped.is_some() || r.new.iter().any(|i| i.level == "error")) {
                std::process::exit(1);
            }
        }
        "sets" => {
            let r = sets::report(&w, map().ok().as_ref());
            if js {
                out(json!(r))
            } else if clones {
                r.clones.iter().for_each(|c| println!("{:>4.0}%  {} ({}) = {} ({}), {} counties", c.overlap * 100., c.title, c.set, c.same_as, c.other_set, c.counties));
            } else {
                println!("{} of {} counties lie in a set ({:.1}%). In 0, 1, 2 ... sets: {:?}", r.in_any_set, r.land, r.in_any_set as f32 * 100. / r.land as f32, r.depth);
                println!("{:<30}{:>8}{:>7}{:>7}  {:<18}{:>7}{:>7}{:>9}{:>9}", "set", "counties", "map", "area", "d / k / e / h", "copies", "near", "doubled", "complete");
                for s in &r.sets {
                    let t = format!("{} / {} / {} / {}", s.titles[2], s.titles[3], s.titles[4], s.titles[5]);
                    println!("{:<30}{:>8}{:>6.1}%{:>6.1}%  {:<18}{:>7}{:>7}{:>9}{:>8.0}%", s.name, s.counties, s.map_percent, s.area_percent, t, s.clones, s.near_clones, s.doubled, s.complete_percent);
                }
            }
        }
        "state" => {
            let s = history::State::at(&w, date(need(1, "a date")?)?);
            if let Some(k) = arg(2) {
                let i = *w.title_ix.get(k).ok_or_else(|| format!("no title {k}"))?;
                let key = |i: Option<u32>| i.map(|i| w.titles[i as usize].key.as_str()).unwrap_or("-");
                println!("{} ({k}) on {} ({})", w.name(k), s.date, p.calendar.label(s.date.0));
                println!("  defined    {}", w.at(w.titles[i as usize].file, w.titles[i as usize].line));
                println!("  de jure    {}", key(s.de_jure[i as usize]));
                println!("  liege      {}", key(s.liege[i as usize]));
                println!("  government {}", s.government[i as usize].as_deref().unwrap_or("-"));
                if let Some(h) = s.holder[i as usize] {
                    println!("  holder     {} ({})", w.person_name(&s.who[h as usize]), s.who[h as usize]);
                    println!("  rulers up  {}", s.chain(h).iter().map(|x| w.person_name(&s.who[*x as usize])).collect::<Vec<_>>().join(" < "));
                    println!("  counties   {}", s.realms(&w)[h as usize].len());
                }
            } else {
                let b = lore::biggest(&w, &s, 40);
                if js { out(json!(b)) } else { b.iter().for_each(|(a, t, n)| println!("{n:>5}  {:<34} {} ({a})", w.name(t), w.person_name(a))) }
            }
        }
        "vanilla" => {
            let r = vanilla::report(&w);
            if js {
                out(json!(r))
            } else {
                println!("{} of {} characters are the base game's", r.vanilla_people, r.people);
                r.starts.iter().for_each(|(n, a, v, m, x)| println!("{n:<16} {a} counties: {v} held by a base game character, {m} by a made-up lord, {x} by nobody"));
                println!("{} titles have base game holders; those with one at the main start:", r.rows.len());
                r.rows.iter().filter(|r| r.at_start).take(40).for_each(|r| println!("  {:>4.0}%  {:<30} {} ({})", r.percent, r.name, r.title, w.person_name(&r.holder)));
            }
        }
        "gaps" => {
            let g = vanilla::gaps(&w, date(need(1, "a date")?)?);
            if js { out(json!(g)) } else { g.iter().for_each(|(k, c)| println!("{:>4}  {:<30} {}", c.len(), w.name(k), c.iter().take(6).cloned().collect::<Vec<_>>().join(" "))) }
        }
        "text" => {
            use loretext::*;
            let t = Texts::load(&w)?;
            let mut v = load_drafts(&p)?;
            let mut notes = t.rebase(&mut v);
            let kind = |s: &str| t.kinds.iter().position(|k| k.name.to_lowercase().contains(&s.to_lowercase())).ok_or_else(|| format!("no kind {s}: {}", t.kinds.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ")));
            match arg(1) {
                Some("kinds") => {
                    for (i, k) in t.kinds.iter().enumerate() {
                        println!("{:>6}  {:<32} {}", t.all.iter().filter(|x| x.kind == i).count(), k.name, k.seen);
                    }
                }
                Some("show") => {
                    let k = need(2, "a key")?;
                    let x = t.get(k);
                    let now = t.now(&v, k);
                    if js {
                        out(json!({ "text": x, "now": now }));
                        return Ok(());
                    }
                    if x.is_none() && now.is_empty() {
                        return Err(format!("there is no lore text {k}"));
                    }
                    if let Some(x) = x {
                        println!("{}  ({}, {}:{})", x.label, t.kinds[x.kind].name, x.file, x.line);
                    }
                    println!("{now}\n\n{}", shown(&w, now));
                }
                Some("set") => {
                    let (k, s) = (need(2, "a key")?, need(3, "a text")?);
                    let s = match s.strip_prefix('@') { Some(f) => std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?, None => s.to_string() };
                    keep(&mut v, t.edit(k, if s.trim() == "-" { "" } else { s.strip_suffix('\n').unwrap_or(&s) }));
                    save_drafts(&p, &v)?;
                    notes = t.check(&w, &v);
                    notes.iter().filter(|n| n.id == k).for_each(|n| println!("{} {}", if n.stop { "STOP" } else { "note" }, n.text));
                    println!("{} waiting; lrt text build shows and writes them", v.len());
                }
                Some("missing") => {
                    let m = t.missing(&w, &history::State::at(&w, at.as_deref().map(date).transpose()?.unwrap_or(p.main_start())), kind(need(2, "a kind")?)?);
                    if js { out(json!(m)) } else { m.iter().for_each(|m| println!("{:<50} {:<30} {}", m.0, m.1, m.2)) }
                }
                Some("drop") => {
                    let (k, n) = (need(2, "a key, or all")?, v.len());
                    v.retain(|x| k != "all" && x.key != k);
                    save_drafts(&p, &v)?;
                    println!("{} forgotten, {} waiting", n - v.len(), v.len());
                }
                Some("build") => {
                    let b = build(&w, &t, &v)?;
                    notes.extend(b.notes.iter().cloned());
                    notes.dedup();
                    notes.iter().for_each(|n| println!("note {}: {}", n.id, n.text));
                    for f in &b.files {
                        println!("{}", f.path);
                        let s = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
                        write::diff(&f.before.as_deref().map(s).unwrap_or_default(), &s(&f.after)).iter().filter(|l| l.0 != ' ').for_each(|(c, n, t)| println!("{n:>6} {c} {}", t.chars().take(220).collect::<String>()));
                    }
                    if to_mod {
                        if !yes {
                            return Err("nothing written. Add --yes to write this.".into());
                        }
                        println!("written. Backup: {}", apply(&p, &b)?.folder.display());
                    }
                }
                _ => {
                    let q: Vec<String> = args[1..].join(" ").to_lowercase().split_whitespace().map(String::from).collect();
                    let only = as_key.as_deref().map(kind).transpose()?;
                    let hit: Vec<&Text> = t.all.iter().filter(|x| only.map_or(!t.kinds[x.kind].rest, |k| x.kind == k) && { let s = format!("{} {} {}", x.key, x.label, x.raw).to_lowercase(); q.iter().all(|q| s.contains(q)) }).collect();
                    if js { out(json!(hit)) } else { hit.iter().for_each(|x| println!("{:<46} {:<28} {}", x.key, x.label.chars().take(28).collect::<String>(), shown(&w, &x.raw).replace('\n', " ").chars().take(110).collect::<String>())) }
                }
            }
        }
        "lore" if matches!(arg(1), Some("show" | "set" | "link" | "unlink" | "new" | "remove" | "drop" | "build")) => {
            use loreedit::*;
            let b = Book::load(&p)?;
            let mut v = load_drafts(&p)?;
            let old = b.rebase(&mut v);
            let told = |v: &[Note]| v.iter().for_each(|n| println!("{} {}: {}", if n.stop { "STOP" } else { "note" }, n.id, n.text));
            let id = || need(2, "an entry");
            let open = |v: &[Edit], id: &str| v.iter().find(|x| x.id == id).cloned().or_else(|| b.edit(id)).ok_or_else(|| format!("there is no entry {id}"));
            let say = |id: &str, f: &Form| {
                println!("{id}  {}  {}", p.calendar.label(p.calendar.to_game(f.year)), f.title);
                println!("  {}", f.summary);
                println!("  source    {}\n  regions   {}", b.source_name(&f.source), f.regions.join(", "));
                if let Some(r) = f.replaces.as_ref().filter(|r| !r.is_empty()) {
                    println!("  replaces  {}", r.join(", "));
                }
                if !f.aside.is_empty() {
                    println!("  set aside {}", f.aside);
                }
                f.links.iter().for_each(|l| println!("  told by   {} {} (by hand)", l[0], l[1]));
                f.not.iter().for_each(|l| println!("  not       {} {}", l[0], l[1]));
            };
            let keep_it = |v: &mut Vec<Edit>, x: Edit| -> Result<(), String> {
                match &x.now { Some(f) => say(&x.id, f), None => println!("{} goes", x.id) }
                keep(v, x);
                save_drafts(&p, v)?;
                println!("{} waiting; lrt lore build shows and writes them", v.len());
                Ok(())
            };
            if let Some(s) = b.shut.as_ref().filter(|_| !matches!(arg(1), Some("build" | "show"))) {
                return Err(s.clone());
            }
            match arg(1).unwrap() {
                "show" => {
                    let x = open(&v, id()?)?;
                    let e = b.entry(&x.id);
                    if js {
                        out(json!({ "now": x.now, "entry": e }));
                        return Ok(());
                    }
                    if let Some(f) = &x.now { say(&x.id, f) }
                    if let Some(e) = e {
                        if !e.decided && !e.replaces.is_empty() {
                            println!("  perhaps replaces {} (a guess)", e.replaces.join(", "));
                        }
                        if !e.replaced_by.is_empty() {
                            println!("  replaced by {}", e.replaced_by.join(", "));
                        }
                        e.found.iter().filter(|t| t.how != "manual").for_each(|t| println!("  told by   {} {} ({}: {})", t.kind, t.key, t.how, t.terms.join(", ")));
                        if !e.text.is_empty() {
                            println!("\n{}", e.text);
                        }
                    }
                    if x.was != x.now {
                        println!("\n(changed, not written yet)");
                    }
                }
                "set" => {
                    let mut x = open(&v, id()?)?;
                    let f = x.now.as_mut().ok_or("it is to be removed; drop that first")?;
                    let (k, t) = (need(3, "a field")?, need(4, "a value")?);
                    let t = if t == "-" { "" } else { t };
                    let list = || t.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
                    match k {
                        "year" => f.year = year_of(&p.calendar, t).ok_or("no year: write 1019 or 44 BC")?,
                        "title" => f.title = t.into(),
                        "summary" | "text" => f.summary = t.into(),
                        "regions" | "region" => f.regions = list(),
                        "replaces" => f.replaces = if t == "?" { None } else { Some(list()) },
                        "aside" => f.aside = t.into(),
                        "draft" if b.entry(&x.id).is_none_or(|e| e.text.is_empty()) => f.draft = ["yes", "true", "1"].contains(&t),
                        _ => return Err(format!("no field {k} to change here: year, title, summary, regions, replaces, aside (draft for entries of their own)")),
                    }
                    keep_it(&mut v, x)?;
                }
                c @ ("link" | "unlink") => {
                    let mut x = open(&v, id()?)?;
                    let l: Link = [need(3, "a kind")?.into(), need(4, "a key")?.into()];
                    if !KINDS.contains(&l[0].as_str()) {
                        return Err(format!("kinds are {}", KINDS.join(", ")));
                    }
                    let found = b.entry(&x.id).is_some_and(|e| e.found.iter().any(|t| t.how != "manual" && t.kind == l[0] && t.key == l[1]));
                    let f = x.now.as_mut().ok_or("it is to be removed; drop that first")?;
                    let there = f.links.contains(&l);
                    f.links.retain(|y| *y != l);
                    f.not.retain(|y| *y != l);
                    if c == "link" {
                        if !found { f.links.push(l) }
                    } else if found {
                        f.not.push(l);
                    } else if !there {
                        return Err("the entry has no such link".into());
                    }
                    keep_it(&mut v, x)?;
                }
                "new" => {
                    let mut x = b.new_entry(&v, as_key.as_deref().unwrap_or(TEAM.0), year_of(&p.calendar, need(2, "a year")?).ok_or("no year: write 1019 or 44 BC")?);
                    let f = x.now.as_mut().unwrap();
                    (f.title, f.summary) = (need(3, "a title")?.into(), need(4, "a text")?.into());
                    keep_it(&mut v, x)?;
                }
                "remove" => {
                    let x = open(&v, id()?)?;
                    if b.entry(&x.id).is_some_and(|e| !e.text.is_empty()) {
                        return Err("it stands in a document: set it aside instead (lrt lore set <id> aside \"why\")".into());
                    }
                    keep_it(&mut v, Edit { now: None, ..x })?;
                }
                "drop" => {
                    let (k, n) = (need(2, "an entry, or all")?, v.len());
                    v.retain(|x| k != "all" && x.id != k);
                    save_drafts(&p, &v)?;
                    println!("{} forgotten, {} waiting", n - v.len(), v.len());
                }
                _ => {
                    told(&old);
                    if !v.is_empty() {
                        let n = b.check(&v, Some((&w, &Places::load(&w))));
                        told(&n);
                        for (f, d) in preview(&p, &v)? {
                            println!("{f}");
                            d.iter().filter(|l| l.0 != ' ').for_each(|(c, n, t)| println!("{n:>6} {c} {t}"));
                        }
                    }
                    let r = build(&w, &v)?;
                    r.said.iter().for_each(|t| println!("note {t}"));
                    println!("{}; {} files would change", r.count, r.files.len());
                    if to_mod {
                        if !yes {
                            return Err("nothing written. Add --yes to write this.".into());
                        }
                        println!("written. Backup: {}", apply(&p, &r)?.folder.display());
                    }
                }
            }
        }
        "lore" => {
            let q = args[1..].join(" ").to_lowercase();
            let v: Vec<_> = lore::load(&w)?.into_iter().filter(|e| (!untold || e.untold) && (q.is_empty() || format!("{} {} {}", e.title, e.summary, e.label).to_lowercase().contains(&q))).collect();
            if js { out(json!(v)) } else { v.iter().for_each(|e| println!("{:<9} {} {} [{}]", e.label, if e.out() { "x" } else if e.untold { "·" } else { "✓" }, e.title, e.id)) }
        }
        "ideas" => {
            let v = lore::bookmark_ideas(&w, &lore::load(&w)?, 12);
            if js {
                out(json!(v))
            } else {
                for i in v {
                    println!("{} ({})  score {:.1}\n   {}\n   {} of {} counties held, {} by made-up lords", i.label, i.date, i.score, i.why, i.held, i.counties, i.made_up);
                    println!("   realms: {}", i.realms.iter().take(4).map(|r| format!("{} {}", w.name(&r.1), r.2)).collect::<Vec<_>>().join(", "));
                    i.events.iter().take(5).for_each(|e| println!("     {} {}", e.label, e.title));
                }
            }
        }
        "suggest" => {
            let v = suggestions(&w, &every(), map().ok().as_ref());
            if js { out(json!(v)) } else { v.iter().for_each(|s| println!("{} [{}] {}\n      {}", "!".repeat(s.urgency as usize), s.area, s.text, s.because)) }
        }
        "bookmark" | "character" => {
            let f = need(1, "a draft file")?;
            let b = std::fs::read(f).map_err(|e| format!("{f}: {e}"))?;
            let bad = |e: serde_json::Error| format!("{f}: {e}");
            let (c, r) = if cmd == "bookmark" {
                let d: drafts::Bookmark = serde_json::from_slice(&b).map_err(bad)?;
                (d.check(&w), d.write(&w))
            } else {
                let d: drafts::Person = serde_json::from_slice(&b).map_err(bad)?;
                (d.check(&w), d.write(&w))
            };
            c.iter().for_each(|(stop, s)| println!("{} {s}", if *stop { "STOP" } else { "note" }));
            if to_list {
                let bad = |e: serde_json::Error| format!("{f}: {e}");
                let mut l = write::load_list(&p)?;
                write::add(&mut l, if cmd == "bookmark" { write::Change::NewBookmark { draft: serde_json::from_slice(&b).map_err(bad)? } } else { write::Change::NewPerson { draft: serde_json::from_slice(&b).map_err(bad)? } });
                write::save_list(&p, &l)?;
            }
            println!("written to {}", r?.display());
        }
        "port" => {
            let r = port::port(&w, Path::new(need(1, "the folder of a mod")?), arg(2).map(Path::new))?;
            if js {
                out(json!(r))
            } else {
                println!("{}: {} files", r.from, r.files.len());
                for (a, t) in [("add", "can be added as they are, after renaming and dates"), ("merge", "merged into the base's copy of a game file"), ("by hand", "need a person"), ("off", "change a game file the base switches off"), ("asset", "pictures, models and sounds")] {
                    println!("{:>6} {t}", r.count(a));
                }
                println!("{:>6} dates moved, {} different keys renamed", r.files.iter().map(|f| f.dates).sum::<usize>(), r.files.iter().flat_map(|f| f.renamed.keys()).collect::<Set<_>>().len());
                r.notes.iter().for_each(|n| println!("  note: {n}"));
                for f in r.files.iter().filter(|f| f.action == "by hand").take(25) {
                    println!("  by hand: {} ({})", f.path, f.why);
                }
                for f in r.files.iter().filter(|f| !f.also_ours.is_empty()).take(15) {
                    println!("  both define: {} in {}", f.also_ours.iter().take(4).cloned().collect::<Vec<_>>().join(", "), f.path);
                }
                let u: Set<&String> = r.files.iter().flat_map(|f| &f.unknown).collect();
                println!("  {} titles or characters it names are not in the base", u.len());
                if !r.out.is_empty() {
                    println!("  written to {}", r.out);
                }
            }
        }
        "tool" => {
            let (v, bad) = tools::load_all(&p.home);
            bad.iter().for_each(|b| eprintln!("cannot read {b}"));
            let Some(n) = arg(1) else {
                v.iter().for_each(|t| println!("{:<34} {}\n{:<34} {}", t.file, t.name, "", t.about));
                return Ok(());
            };
            let t = v.iter().find(|t| t.file == n || t.file == format!("{n}.json") || t.name.eq_ignore_ascii_case(n)).ok_or_else(|| format!("no tool '{n}' in tools/"))?;
            let t = tools::Tool { at: at.unwrap_or(t.at.clone()), ..t.clone() };
            let r = tools::run(&w, &t, &every)?;
            if let Some(f) = csv {
                project::save(Path::new(&f), &r.csv())?;
                println!("{} rows written to {f}", r.rows.len());
            } else if js {
                out(json!(r));
            } else {
                println!("{}", r.columns.join(" | "));
                r.rows.iter().for_each(|x| println!("{}", x.join(" | ")));
                println!("{} rows", r.rows.len());
            }
        }
        "changes" | "write" => {
            let l = write::load_list(&p)?;
            if l.is_empty() {
                println!("There are no changes on the list.");
                return Ok(());
            }
            let r = write::plan(&w, &l);
            if js && cmd == "changes" {
                out(json!(r));
                return Ok(());
            }
            println!("Mod {}\nBranch {}", p.mod_path.display(), if r.branch.is_empty() { "(no git)" } else { &r.branch });
            l.iter().for_each(|c| println!("* {}", c.say(&w)));
            for f in &r.files {
                println!("\n{}{}", f.path, if f.new { "  (new)" } else { "" });
                f.diff.iter().take(80).for_each(|(s, n, t)| println!("{s}{n:>6} {t}"));
            }
            r.stops.iter().for_each(|s| println!("STOP {s}"));
            r.warnings.iter().for_each(|s| println!("note {s}"));
            r.new_faults.iter().take(40).for_each(|i| println!("new fault ({}) {} {} {}", i.level, i.key, i.kind, i.text));
            println!("{} new faults, {} fewer", r.new_faults.len(), r.gone_faults.len());
            r.after.iter().for_each(|s| println!("afterwards: {s}"));
            if cmd == "write" {
                if !yes {
                    return Err("nothing written. Add --yes to write this.".into());
                }
                let d = write::apply(&p, &r)?;
                write::save_list(&p, &[])?;
                println!("written. Backup: {}", d.folder.display());
            }
        }
        "newset" => {
            let all = setdraft::load(&p);
            let find = |k: &str| all.iter().find(|x| x.0 == k).map(|x| x.1.clone()).ok_or_else(|| format!("there is no draft {k} in drafts/sets"));
            match arg(1) {
                None => {
                    all.iter().for_each(|(k, d)| println!("draft    {k:<24} {}, {} kingdoms", d.name, d.kingdoms.len()));
                    setdraft::library(&p).iter().filter(|e| e.land.len() > 1).for_each(|e| println!("library  {:<24} {}, {} lands ({})", e.id, e.name, e.land.len(), e.status));
                }
                Some("from") => {
                    let n = need(2, "an entry of the library or a file")?;
                    let mut d = match setdraft::library(&p).iter().find(|e| e.id == n) {
                        Some(e) => e.draft(),
                        None => setdraft::read_shared(&std::fs::read(n).map_err(|e| format!("{n}: {e}"))?)?,
                    };
                    if let Some(k) = as_key {
                        d.key = k;
                    }
                    if all.iter().any(|x| x.0 == d.key) {
                        return Err(format!("there is a draft {} already. Choose another key with --as.", d.key));
                    }
                    println!("{}", d.save(&p)?.display());
                }
                Some("share") => {
                    let d = find(need(2, "a draft")?)?;
                    let f = need(3, "a file to write")?;
                    project::save(Path::new(f), &(serde_json::to_string_pretty(&d.shared()).unwrap() + "\n"))?;
                    println!("{f}");
                }
                Some(x @ ("check" | "build")) => {
                    let mut d = find(need(2, "a draft")?)?;
                    let s = setdraft::Stock::load(&w);
                    if fill {
                        d.seats(&w, &s);
                        d.fill();
                        d.save(&p)?;
                    }
                    let n = d.check(&w, &s, map().ok().as_ref());
                    if x == "check" {
                        if js {
                            out(json!({ "notes": n, "reach": d.reach(&w, &s) }));
                            return Ok(());
                        }
                        n.iter().for_each(|n| println!("{} {}: {}", if n.stop { "STOP" } else { "note" }, setdraft::STEPS[n.step], n.text));
                        for r in d.reach(&w, &s) {
                            println!("{:<28}{:>4} counties, {} needed", r.kingdom, r.counties, r.needed);
                            r.at.iter().for_each(|(a, who, c, can, right)| println!("      {a:<16}{c:>3}  {who}{}{}", if *can { ", could restore it at once" } else { "" }, if *right { "" } else { " (no right)" }));
                        }
                        return Ok(());
                    }
                    let b = setbuild::build(&w, &s, &d, &|t| println!("  {t}"))?;
                    for f in &b.files {
                        println!("{} {} ({} bytes)", if f.before.is_none() { "new    " } else { "changed" }, f.path, f.after.len());
                    }
                    b.stops.iter().for_each(|n| println!("STOP {n}"));
                    b.notes.iter().for_each(|n| println!("note {n}"));
                    b.new_faults.iter().for_each(|i| println!("new fault ({}) {} {} {}", i.level, i.key, i.kind, i.text));
                    if to_mod {
                        if !yes {
                            return Err("nothing written. Add --yes to write this.".into());
                        }
                        println!("written. Backup: {}", setbuild::apply(&p, &d, &b)?.folder.display());
                    }
                }
                Some(x) => return Err(format!("newset does not know '{x}'")),
            }
        }
        "provinces" => {
            let all = land::drafts(&p);
            let find = |k: &str| all.iter().find(|x| x.0 == k).ok_or_else(|| format!("there is no draft {k} in drafts/provinces")).and_then(|x| land::load(&x.1));
            let told = |v: &[land::Note]| v.iter().for_each(|n| println!("{} {}{}", if n.stop { "STOP" } else { "note" }, n.text, n.at.map_or(String::new(), |a| format!("  (at {}, {})", a.0, a.1))));
            let mut l = land::Land::load(&w)?;
            match arg(1) {
                None => {
                    let f = l.faults(&w);
                    if js {
                        out(json!({ "faults": f, "drafts": all.iter().map(|x| &x.0).collect::<Vec<_>>() }));
                        return Ok(());
                    }
                    println!("{} provinces, next number {}", l.stat.iter().filter(|s| s.n > 0).count(), l.first);
                    told(&f);
                    for (k, _) in &all {
                        let d = find(k)?;
                        println!("draft {k}: {} points, {} new baronies", d.runs.iter().map(|r| r[1]).sum::<u32>(), d.made.len());
                    }
                }
                Some("take") => {
                    let f = Path::new(need(2, "a picture")?);
                    let (_, said) = l.take(&w, f)?;
                    said.iter().for_each(|x| println!("{x}"));
                    let d = l.draft(&as_key.unwrap_or_else(|| f.file_stem().unwrap_or_default().to_string_lossy().into_owned()));
                    if d.runs.is_empty() {
                        return Err("the picture is the same as the mod's".into());
                    }
                    println!("{}", land::save(&p, &d)?.display());
                }
                Some("name") => {
                    let mut d = find(need(2, "a draft")?)?;
                    let m = d.made.get_mut(&need(3, "a number")?.parse().unwrap_or(0)).ok_or("the draft has no new barony of that number")?;
                    (m.key, m.name) = (need(4, "a key")?.into(), need(5, "a name")?.into());
                    if let Some(h) = arg(6) {
                        m.holding = h.into();
                    }
                    println!("{}", land::save(&p, &d)?.display());
                }
                Some("layer") => {
                    l.open(&find(need(2, "a draft")?)?)?.iter().for_each(|x| println!("{x}"));
                    l.layer(Path::new(need(3, "a picture to write")?))?;
                }
                Some("build") => {
                    let d = find(need(2, "a draft")?)?;
                    l.open(&d)?.iter().for_each(|x| println!("{x}"));
                    let drop_roads = drop_roads || d.drop_roads;
                    told(&l.check(&w, drop_roads));
                    let b = l.plan(&w, drop_roads)?;
                    for f in &b.files {
                        println!("{} {} ({} bytes)", if f.before.is_none() { "new    " } else { "changed" }, f.path, f.after.len());
                    }
                    b.stops.iter().for_each(|n| println!("STOP {n}"));
                    b.notes.iter().for_each(|n| println!("note {n}"));
                    b.new_faults.iter().for_each(|i| println!("new fault ({}) {} {} {}", i.level, i.key, i.kind, i.text));
                    if to_mod {
                        if !yes {
                            return Err("nothing written. Add --yes to write this.".into());
                        }
                        println!("written. Backup: {}", land::apply(&p, &d.name, &b)?.folder.display());
                    }
                }
                Some(x) => return Err(format!("provinces does not know '{x}'")),
            }
        }
        "maps" => {
            let cards = match &draft {
                Some(f) => {
                    let d: drafts::Bookmark = serde_json::from_slice(&std::fs::read(f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| format!("{f}: {e}"))?;
                    vec![cards::of_draft(&d).ok_or("the draft has no date")?]
                }
                None => cards::list(&w),
            };
            let want = &args[1..];
            if let Some(x) = want.iter().find(|x| !cards.iter().any(|c| c.key == **x)) {
                return Err(format!("there is no bookmark {x}"));
            }
            let pick: Vec<&cards::Card> = if draft.is_some() { cards.iter().collect() } else if want.is_empty() { cards::kept(&w, &cards) } else { cards.iter().filter(|c| want.contains(&c.key)).collect() };
            let t = Instant::now();
            let a = cards::Atlas::load(&w)?;
            let t1 = t.elapsed().as_secs_f64();
            let drawn = cards::draw_all(&w, &a, &pick, &cards::load_hands(&p)?);
            let t2 = t.elapsed().as_secs_f64();
            let dir = out_to.map_or(p.home.join("drafts/bookmark_maps"), PathBuf::from);
            let (mut rows, mut good) = (Vec::new(), Vec::new());
            // pictures and comparison, all at once
            let against: Vec<cards::Diff> = cards::save_all(&w, &pick, &drawn, &dir)?;
            for (i, (c, r)) in pick.iter().zip(&drawn).enumerate() {
                let d = match r {
                    Ok(d) => d,
                    Err(e) => {
                        println!("STOP {e}");
                        continue;
                    }
                };
                let x = &against[i];
                if !js {
                    let say = |v: &Option<f32>| v.map_or("no picture".into(), |v| format!("{:.0}%", v * 100.));
                    println!("{}{}  scale {:.2}{}", c.key, if c.off { " (closed)" } else { "" }, d.scale, if x.ground.is_none() { ", not in the mod yet" } else if x.old() { ", the mod's map is out of date" } else { "" });
                    for (s, y) in d.spots.iter().zip(&x.shapes) {
                        println!("    {:<34}{:>4} counties   at {:>4} {:>4}{}   borders changed: {}", s.name, s.counties, s.at[0], s.at[1], if s.by_hand { " by hand" } else { "        " }, say(&y.1));
                    }
                    d.notes.iter().for_each(|n| println!("    note {n}"));
                    x.left_over.iter().for_each(|n| println!("    note {n} belongs to no ruler of this bookmark any more"));
                }
                rows.push(json!({ "bookmark": c.key, "scale": d.scale, "crop": d.crop, "rulers": d.spots, "notes": d.notes, "against_the_mod": x }));
                good.push((*c, d));
            }
            if js { out(json!(rows)) } else { println!("{} maps in {}\nmap read in {t1:.1} s, drawn in {:.1} s", good.len(), dir.display(), t2 - t1) }
            if to_mod {
                if !yes {
                    return Err("nothing written into the mod. Add --yes to write these maps.".into());
                }
                if good.len() < pick.len() {
                    return Err("nothing written into the mod: not every map could be drawn.".into());
                }
                let r = cards::write(&w, &good)?;
                println!("{} files written on branch {}. Backup: {}", r.files.len(), r.branch, r.folder.display());
            }
        }
        "place" | "crop" => {
            let k = need(1, "a bookmark")?;
            let all = cards::list(&w);
            let c = all.iter().find(|c| c.key == k).ok_or_else(|| format!("there is no bookmark {k}"))?;
            let mut h = cards::load_hands(&p)?;
            let num = |i: usize| -> Result<f64, String> { need(i, "more numbers")?.parse().map_err(|_| format!("{} is not a number", args[i])) };
            let e = h.entry(k.into()).or_default();
            if cmd == "place" {
                let r = need(2, "a ruler")?;
                let r = &c.rulers.iter().find(|x| !x.beside && (x.name == r || x.name.trim_start_matches("bookmark_") == r)).ok_or_else(|| format!("{r} is not a ruler of {k}"))?.name;
                if arg(3) == Some("-") { e.at.remove(r); } else { e.at.insert(r.clone(), [num(3)? as i32, num(4)? as i32]); }
            } else if arg(2) == Some("-") {
                e.crop = None;
            } else {
                let (x, y, z) = (num(2)?, num(3)?, num(4)?);
                if z - x < 200. {
                    return Err("the piece of map has to be at least 200 points wide".into());
                }
                e.crop = Some([x, y, z, y + (z - x) * cards::H as f64 / cards::W as f64]);
            }
            cards::save_hands(&p, &h)?;
            println!("kept. 'lrt maps {k}' draws it.");
        }
        "pictures" => pictures(&w, &args, js, to_mod, yes, out_to)?,
        "portraits" => {
            let rows = faces::status(&w, &cards::list(&w));
            if take || faces || lend.is_some() {
                let files = || faces::faces(&w, &rows);
                if let Some(n) = &lend {
                    let r = rows.iter().find(|r| r.name == *n || r.name.trim_start_matches("bookmark_") == n).ok_or_else(|| format!("{n} is on no bookmark"))?;
                    let from = arg(1).map(String::from).or_else(|| faces::lenders(&w, &rows, r).first().cloned()).ok_or("nobody to borrow from")?;
                    println!("{} would take the face of {from}", r.name);
                    if yes { println!("written. Backup: {}", faces::stand_in(&w, r, &from)?.folder.display()) }
                } else if take {
                    rows.iter().filter(|r| r.waiting).for_each(|r| println!("take in {} ({} now)", r.name, r.picture.say()));
                    if yes { println!("written. Backup: {}", faces::take_in(&w, &rows)?.folder.display()) }
                } else {
                    let v = files()?;
                    v.iter().for_each(|f| println!("{}", f.path));
                    println!("{} rulers would get the face of their picture", rows.iter().filter(|r| r.face == faces::Face::Random && r.picture == faces::Picture::Own).count());
                    if yes { println!("written. Backup: {}", write::put(&p, v, "faces of the bookmark pictures in play")?.folder.display()) }
                }
                if !yes {
                    return Err("nothing written. Add --yes to write this.".into());
                }
            } else if js {
                out(json!(rows));
            } else {
                for r in &rows {
                    println!("{:<44}{:<26}{:<16}{}{}{}", r.name, r.picture.say(), r.face.say(), if r.waiting { "a dump is waiting  " } else { "" }, if r.off { "(closed)  " } else { "" }, r.why);
                }
                let n = |f: &dyn Fn(&faces::Row) -> bool| rows.iter().filter(|r| f(r)).count();
                println!("{} rulers: {} with their own picture, {} stand-ins, {} other; {} dumps waiting; {} with a random face in play", rows.len(), n(&|r| r.picture == faces::Picture::Own), n(&|r| r.picture == faces::Picture::StandIn), n(&|r| r.picture < faces::Picture::StandIn), n(&|r| r.waiting), n(&|r| r.face == faces::Face::Random));
            }
        }
        "export" => {
            let d = PathBuf::from(need(1, "a folder")?);
            let m = map().ok();
            let l = lore::load(&w)?;
            let s = history::State::at(&w, p.main_start());
            let issues = every();
            let titles: Vec<_> = w.title_ix.values().map(|i| *i as usize).filter(|i| !w.titles[*i].key.starts_with("b_")).map(|i| {
                let t = &w.titles[i];
                json!({ "key": t.key, "name": w.text(&t.key), "capital": t.capital, "color": t.color, "holder": s.holder[i].map(|h| &s.who[h as usize]), "liege": s.liege[i].map(|x| &w.titles[x as usize].key), "de_jure": s.de_jure[i].map(|x| &w.titles[x as usize].key), "government": s.government[i] })
            }).collect();
            let notes = notes::load(&p.home).0;
            for (n, v) in [
                ("about", json!({ "project": p.name, "mod_start": p.main_start().to_string(), "calendar": p.calendar, "format": 1 })),
                ("titles_at_start", json!(titles)),
                ("issues", json!(issues)),
                ("title_sets", json!(sets::report(&w, m.as_ref()))),
                ("base_game_history", json!(vanilla::report(&w))),
                ("bookmark_ideas", json!(lore::bookmark_ideas(&w, &l, 12))),
                ("suggestions", json!(suggestions(&w, &issues, m.as_ref()))),
                ("lore", json!(l)),
                ("notes", json!(notes)),
            ] {
                project::save(&d.join(format!("{n}.json")), &serde_json::to_string_pretty(&v).unwrap())?;
                println!("{}", d.join(format!("{n}.json")).display());
            }
        }
        _ => return Err(format!("unknown command '{cmd}'. Run lrt without anything for the list.")),
    }
    Ok(())
}

/// Tab and Start button of the bookmarks.
fn pictures(w: &World, args: &[String], js: bool, to_mod: bool, yes: bool, out_to: Option<String>) -> Result<(), String> {
    let p = w.project();
    let l = &p.bookmark_pictures;
    let arg = |i: usize| args.get(i).map(|s| s.as_str());
    let need = |i: usize, what: &str| arg(i).ok_or_else(|| format!("pictures needs {what}"));
    let out = |v: serde_json::Value| println!("{}", serde_json::to_string_pretty(&v).unwrap());
    let cards = cards::list(w);
    let mut r = tabs::load(p)?;
    let is = |k: &str| cards.iter().any(|c| c.key == k).then_some(()).ok_or_else(|| format!("there is no bookmark {k}"));
    match arg(1) {
        None => {
            let s = tabs::Shop::open(p)?;
            let rows = tabs::status(w, &s, &cards, &r);
            if js {
                out(json!(rows));
                return Ok(());
            }
            for x in &rows {
                let a = x.painting.as_ref().map_or(String::new(), |f| format!("from {}", s.name(f)));
                println!("{:<34}{:<22}{:<22}{a}{}", x.key, x.tab.say(), x.button.say(), if x.off { "  (closed)" } else { "" });
                if x.narrow.iter().any(|n| n.abs() > 2) {
                    println!("    the screen shows the tab {}% and the button {}% narrower than painted ('lrt pictures right {}')", x.narrow[0], x.narrow[1], x.key);
                }
                if !x.twins.is_empty() {
                    println!("    the same tab as {}", x.twins.join(", "));
                }
                x.notes.iter().for_each(|n| println!("    {n}"));
            }
            println!("{} bookmarks: {} wait to be written, {} without a picture", rows.len(), rows.iter().filter(|x| x.waits()).count(), rows.iter().filter(|x| x.tab == tabs::Has::Missing || x.button == tabs::Has::Missing).count());
        }
        Some("paintings") => {
            let find = args[2..].join(" ").to_lowercase();
            let v: Vec<_> = tabs::paintings(p).into_iter().filter(|s| format!("{} {} {}", s.name, s.credit, s.path).to_lowercase().contains(&find)).collect();
            if js { out(json!(v)) } else { v.iter().for_each(|s| println!("{:<34}{}\n{:34}{}", s.name, if s.credit.is_empty() { "nobody has written down who made it" } else { &s.credit }, "", s.path)) }
        }
        Some("add") => {
            let s = tabs::add_painting(p, Path::new(need(2, "a file")?), need(3, "a name")?, need(4, "what it shows, who made it and when")?, need(5, "its licence")?, arg(6).unwrap_or(""))?;
            println!("{} is among the paintings: {}", s.name, s.path);
        }
        Some("set") => {
            let k = need(2, "a bookmark")?;
            is(k)?;
            let f = need(3, "a painting")?;
            if f == "-" {
                r.remove(k).ok_or_else(|| format!("nothing is set for {k}"))?;
            } else {
                let v = tabs::paintings(p);
                let s = v.iter().find(|s| s.path == f || s.name == f).ok_or_else(|| format!("there is no painting {f}. 'lrt pictures paintings' lists them."))?;
                let g = tabs::read_picture(&tabs::place(p, &s.path))?;
                let mut x = tabs::first(l, &s.path, [g.w, g.h]);
                let num = |i: usize, other: f64| arg(i).map_or(Ok(other), |a| a.parse::<f64>().map_err(|_| format!("{a} is not a number")).and_then(|a| if (0. ..=100.).contains(&a) { Ok(a / 100.) } else { Err(format!("{a} is not between 0 and 100")) }));
                for b in tabs::BOTH {
                    let c = b.cut_mut(&mut x);
                    let wide = num(5, c[2] - c[0])?.min(c[2] - c[0]).max(0.01);
                    let high = (c[3] - c[1]) * wide / (c[2] - c[0]);
                    let (cy, cx) = (num(4, 0.5)?, num(6, 0.5)?);
                    *c = tabs::inside([cx - wide / 2., cy - high / 2., cx + wide / 2., cy + high / 2.]);
                }
                r.insert(k.into(), x);
            }
            tabs::save(p, &r)?;
            println!("kept. 'lrt pictures build {k}' makes them.");
        }
        Some("right") => {
            let want: Vec<String> = if args.len() > 2 { args[2..].to_vec() } else { r.keys().cloned().collect() };
            for k in &want {
                let x = r.get_mut(k).ok_or_else(|| format!("nobody has set how the pictures of {k} are made"))?;
                let g = tabs::read_picture(&tabs::place(p, &x.painting))?;
                x.as_it_was = false;
                for b in tabs::BOTH {
                    let c = b.cut_mut(x);
                    *c = tabs::right([g.w, g.h], *c, b.of(l).aspect());
                }
            }
            tabs::save(p, &r)?;
            println!("{} bookmarks set to the shape the screen shows. 'lrt pictures build' makes them.", want.len());
        }
        Some("build") => {
            let s = tabs::Shop::open(p)?;
            args[2..].iter().try_for_each(|k| is(k))?;
            let keys: Vec<String> = if args.len() > 2 { args[2..].to_vec() } else { tabs::status(w, &s, &cards, &r).iter().filter(|x| x.waits()).map(|x| x.key.clone()).collect() };
            if keys.is_empty() {
                println!("The mod has all of them as they are set.");
                return Ok(());
            }
            let dir = out_to.map_or(p.home.join("drafts/bookmark_pictures"), PathBuf::from);
            let f = tabs::sheet(w, &s, &r, &keys, &dir)?;
            keys.iter().for_each(|k| println!("{k}"));
            println!("sheet: {}", f.display());
            if to_mod {
                if !yes {
                    return Err("nothing written into the mod. Add --yes to write these pictures.".into());
                }
                let x = tabs::write(w, &s, &cards, &r, &keys)?;
                println!("{} files written on branch {}. Backup: {}", x.files.len(), x.branch, x.folder.display());
            }
        }
        Some(x) => return Err(format!("pictures does not know '{x}'")),
    }
    Ok(())
}

fn suggestions(w: &World, issues: &[checks::Issue], m: Option<&map::Raster>) -> Vec<suggest::Suggestion> {
    let l = lore::load(w).unwrap_or_default();
    suggest::run(w, &suggest::Facts {
        issues,
        sets: &sets::report(w, m),
        vanilla: &vanilla::report(w),
        ideas: &lore::bookmark_ideas(w, &l, 6),
        lore: &l,
        log: &errors::read_log(&w.project().logs_path.join("error.log")).map(|x| x.1).unwrap_or_default(),
    })
}

fn show(g: &[errors::Group], n: usize) {
    for x in g.iter().take(n) {
        println!("{:>6}  {:<8} {:<26} {}", x.count, x.level, x.kind.chars().take(26).collect::<String>(), x.first.lines().next().unwrap_or("").chars().take(150).collect::<String>());
        if let Some(p) = x.places.first() {
            println!("{:>43}{p}{}", "", if x.places.len() > 1 { format!("  and {} more", x.places.len() - 1) } else { String::new() });
        }
    }
}

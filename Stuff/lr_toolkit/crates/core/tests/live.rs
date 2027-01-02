//! The hard test for writing: hundreds of changes at once on a whole mod. It needs a COPY of the mod in LR_TEST_MOD:
//!   LR_TEST_MOD=<copy> cargo test --release --test live -- --ignored
use lrt_core::{write::*, *};
use std::{collections::BTreeMap, path::Path};

struct Rng(u64);
impl Rng {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    ["common/landed_titles", "common/bookmarks", "history", "localization/english"]
        .iter()
        .flat_map(|d| ["txt", "yml", "tmp_write"].into_iter().flat_map(|x| parse::files(root, d, x)))
        .map(|(r, p)| (r, std::fs::read(p).unwrap()))
        .collect()
}

/// title -> its entries as text, and every character
fn facts(w: &World) -> (BTreeMap<String, Vec<String>>, BTreeMap<String, String>) {
    let t = w.title_ix.iter().map(|(k, i)| (k.clone(), w.hist[*i as usize].iter().map(|e| format!("{} {:?} {:?} {:?} {:?}", e.date, e.holder, e.liege, e.de_jure, e.government)).collect())).collect();
    let p = w.people.iter().map(|p| (p.key.clone(), format!("{} {} {} {} {} {} {} {:?} {:?} {:?}", p.name, p.dynasty, p.house, p.culture, p.faith, p.father, p.mother, p.birth, p.death, p.traits))).collect();
    (t, p)
}

#[test]
#[ignore]
fn many_changes_and_back() {
    let root = std::path::PathBuf::from(std::env::var("LR_TEST_MOD").expect("LR_TEST_MOD names a copy of the mod"));
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let mut p = Project::load(&home.join("projects/lux_renata.json")).unwrap();
    assert_ne!(p.mod_path, root, "this must be a copy");
    p.mod_path = root.clone();
    p.backups = root.parent().unwrap().join("backups").to_string_lossy().into_owned();
    let start = tree(&root);
    for seed in [7u64, 99, 2027] {
        let w = World::load(p.clone());
        let mut r = Rng(seed * 0x9E3779B97F4A7C15 | 1);
        let mut list = Vec::new();
        let ts: Vec<&String> = { let mut v: Vec<_> = w.title_ix.iter().filter(|(k, i)| !k.starts_with("b_") && !w.hist[**i as usize].is_empty()).map(|x| x.0).collect(); v.sort(); v };
        let ups = |t: &str| -> Vec<&String> { ts.iter().copied().filter(|x| world::tier(x) == world::tier(t) + 1).collect() };
        let ups: BTreeMap<char, Vec<&String>> = "cdke".chars().map(|c| (c, ups(&format!("{c}_x")))).collect();
        for _ in 0..350 {
            let t = ts[r.n(ts.len())];
            let h = &w.hist[w.title_ix[t] as usize];
            // half on a day that is there already, half on a new one
            let date = if r.n(2) == 0 { h[r.n(h.len())].date } else { Date(4700 + r.n(1400) as i32, 1 + r.n(12) as u8, 1 + r.n(28) as u8) };
            let field = TITLE_FIELDS[r.n(4)];
            let value = match field {
                "holder" => w.people[r.n(w.people.len())].key.clone(),
                "government" => "feudal_government".into(),
                _ => match ups.get(&t.chars().next().unwrap()) { Some(u) => u[r.n(u.len())].clone(), None => continue },
            };
            if write_ok(&value) {
                add(&mut list, Change::Title { title: t.clone(), date: date.to_string(), field: field.into(), value: Some(value), note: if r.n(2) == 0 { "test".into() } else { String::new() } });
            }
        }
        for _ in 0..250 {
            let q = &w.people[r.n(w.people.len())];
            let (f, v) = match r.n(5) {
                0 => ("culture", "western_roman".to_string()),
                1 => ("birth", "5001.2.3".into()),
                2 => ("father", w.people[r.n(w.people.len())].key.clone()),
                3 => ("name", "Māra".into()),
                _ => ("rite", "catholic_rome".into()),
            };
            if write_ok(&v) || f == "name" {
                add(&mut list, Change::Person { person: q.key.clone(), field: f.into(), value: Some(v), note: String::new() });
            }
        }
        let mut pl = plan(&w, &list);
        // births that share their date with something are refused by design: drop those and go on
        let refused = pl.stops.len();
        if refused > 0 {
            assert!(pl.stops.iter().all(|s| s.contains("shares its date")), "{:#?}", &pl.stops[..refused.min(5)]);
            list.retain(|c| !matches!(c, Change::Person { field, .. } if field == "birth"));
            pl = plan(&w, &list);
        }
        assert!(pl.ready(), "{:#?}", pl.stops);
        let rec = apply(&p, &pl).unwrap();
        let n = World::load(p.clone());
        let ((ta, pa), (tb, pb)) = (facts(&w), facts(&n));
        // every title and character that was not named is as it was; of the named titles, only the named days differ
        let mut days: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let mut who: Set<&str> = Set::default();
        for c in &list {
            match c {
                Change::Title { title, date, .. } => days.entry(title).or_default().push(format!("{date} ")),
                Change::Person { person, .. } => drop(who.insert(person)),
                _ => {}
            }
        }
        assert_eq!((ta.len(), pa.len()), (tb.len(), pb.len()));
        for (k, a) in &ta {
            let cut = |v: &Vec<String>| v.iter().filter(|e| !days.get(k.as_str()).is_some_and(|d| d.iter().any(|d| e.starts_with(d.as_str())))).cloned().collect::<Vec<_>>();
            assert_eq!(cut(a), cut(&tb[k]), "{k}");
        }
        for (k, a) in pa.iter().filter(|x| !who.contains(x.0.as_str())) {
            assert_eq!(a, &pb[k], "{k}");
        }
        assert!(n.parse_errors.len() == w.parse_errors.len());
        // the same list again changes nothing
        let again = plan(&n, &list);
        assert!(again.files.is_empty(), "{:#?}", again.files.iter().map(|f| &f.diff).collect::<Vec<_>>());
        // files nobody named are untouched
        let (mid, named) = (tree(&root), rec.files.iter().map(|f| f.path.as_str()).collect::<Set<_>>());
        assert!(mid.keys().eq(start.keys()));
        assert!(start.iter().all(|(k, v)| named.contains(k.as_str()) || *v == mid[k]));
        println!("seed {seed}: {} changes in {} files, {refused} refused births", list.len(), rec.files.len());
        // a file changed by hand since stops the undo, and nothing is half undone
        let f = root.join(&rec.files[rec.files.len() / 2].path);
        let keep = std::fs::read(&f).unwrap();
        std::fs::write(&f, [&keep[..], b"# by hand\n"].concat()).unwrap();
        assert!(undo(&p, &rec).is_err());
        std::fs::write(&f, &keep).unwrap();
        assert!(tree(&root) == mid);
        undo(&p, &rec).unwrap();
        assert!(tree(&root) == start, "not every byte came back");
        assert!(undo(&p, &records(&p)[0]).is_err(), "undone twice");
    }
    // a plan made before the file changed is refused
    let w = World::load(p.clone());
    let l = [Change::Title { title: "k_warlord_dumnonia".into(), date: "6066.1.1".into(), field: "government".into(), value: Some("feudal_government".into()), note: String::new() }];
    let pl = plan(&w, &l);
    let f = root.join(&pl.files[0].path);
    let keep = std::fs::read(&f).unwrap();
    std::fs::write(&f, [&keep[..], b"\n"].concat()).unwrap();
    assert!(apply(&p, &pl).is_err());
    std::fs::write(&f, &keep).unwrap();
    assert!(tree(&root) == start);
}

fn write_ok(v: &str) -> bool {
    !v.is_empty() && v.chars().all(|c| c.is_alphanumeric() || "_-.'".contains(c))
}

/// Maps and portraits: written into the copy, read back, and undone to the last byte.
#[test]
#[ignore]
fn maps_and_portraits_and_back() {
    let root = std::path::PathBuf::from(std::env::var("LR_TEST_MOD").expect("LR_TEST_MOD names a copy of the mod"));
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let mut p = Project::load(&home.join("projects/lux_renata.json")).unwrap();
    assert_ne!(p.mod_path, root, "this must be a copy");
    p.mod_path = root.clone();
    p.backups = root.parent().unwrap().join("backups_maps").to_string_lossy().into_owned();
    p.portraits.dump_path = root.parent().unwrap().join("dump");
    let all = |r: &Path| -> BTreeMap<String, Vec<u8>> {
        ["common/bookmarks", "common/bookmark_portraits", "common/dna_data", "history/characters", "gfx/interface/bookmarks"]
            .iter()
            .flat_map(|d| ["txt", "dds", "tmp_write"].into_iter().flat_map(|x| parse::files(r, d, x)))
            .map(|(r, p)| (r, std::fs::read(p).unwrap()))
            .collect()
    };
    let start = all(&root);
    let w = World::load(p.clone());
    let cards = cards::list(&w);
    let kept = cards::kept(&w, &cards);
    assert!(kept.len() >= 20 && kept.iter().any(|c| c.off));
    let a = cards::Atlas::load(&w).unwrap();
    // one ruler placed by hand, all others by the toolkit
    let (k, r) = (&kept[1].key, &kept[1].rulers[0].name);
    let mut hands = cards::Hands::new();
    hands.entry(k.clone()).or_default().at.insert(r.clone(), [777, 333]);
    let drawn: Vec<_> = cards::draw_all(&w, &a, &kept, &hands).into_iter().map(|d| d.unwrap()).collect();
    let again = cards::draw_all(&w, &a, &kept[..3], &hands);
    for (x, y) in drawn.iter().zip(&again) {
        let y = y.as_ref().unwrap();
        assert!(x.base.v == y.base.v && x.spots.iter().zip(&y.spots).all(|(a, b)| a.at == b.at), "the same map twice is not the same");
    }
    let both: Vec<_> = kept.iter().copied().zip(&drawn).collect();
    let rec = cards::write(&w, &both).unwrap();
    println!("{} files written for {} maps", rec.files.len(), both.len());

    let n = World::load(p.clone());
    let now = cards::list(&n);
    assert_eq!(now.len(), cards.len());
    let sh = p.bookmark_maps.shift;
    for (c, d) in &both {
        let m = now.iter().find(|x| x.key == c.key).unwrap();
        assert_eq!((m.off, m.date, m.rulers.len()), (c.off, c.date, c.rulers.len()));
        for s in &d.spots {
            let q = m.rulers.iter().find(|r| r.name == s.name && !r.beside).unwrap();
            assert_eq!(q.position, Some([s.at[0] + sh[0], s.at[1] + sh[1]]), "{} {}", c.key, s.name);
        }
        for (a, b) in m.rulers.iter().zip(&c.rulers) {
            assert_eq!((&a.name, &a.person, &a.title, &a.government), (&b.name, &b.person, &b.title, &b.government));
        }
        let x = cards::compare(&p, m, d);
        assert!(!x.old() && x.moved.is_empty() && x.ground.unwrap() < 3. && x.shapes.iter().all(|s| s.1.unwrap() < 0.001), "{} {x:?}", c.key);
    }
    let q = now.iter().find(|x| x.key == *k).unwrap().rulers[0].position;
    assert_eq!(q, Some([777 + sh[0], 333 + sh[1]]));
    // nothing but positions changed in the scripts
    for (f, b) in all(&root) {
        if f.ends_with(".txt") && start[&f] != b {
            let rx = regex::Regex::new(r"position = \{[^}]*\}").unwrap();
            let plain = |b: &[u8]| rx.replace_all(std::str::from_utf8(b).unwrap(), "P").into_owned();
            assert_eq!(plain(&start[&f]), plain(&b), "{f}");
        }
    }
    // a second write finds only what the first did not do
    let same: Vec<_> = now.iter().filter(|c| kept.iter().any(|k| k.key == c.key)).zip(&drawn).collect();
    assert!(cards::write(&n, &same).is_err());

    // portraits: a dump for a ruler with a stand-in, a stand-in for one without a picture, and the faces in play
    let rows = faces::status(&n, &now);
    let st = rows.iter().find(|r| r.picture == faces::Picture::StandIn && r.face == faces::Face::Random && !r.off).unwrap().clone();
    let lend = faces::lenders(&n, &rows, &st)[0].clone();
    let text = parse::read(&root.join(format!("common/bookmark_portraits/{lend}.txt")));
    let own = text.replace(&lend, &st.name).lines().map(|l| if l.contains("History database id:") { format!("# History database id:{}", st.person) } else { l.to_string() }).collect::<Vec<_>>().join("\n");
    project::save(&p.portraits.dump_path.join(format!("{}.txt", st.name)), &own).unwrap();
    let rows = faces::status(&n, &now);
    assert_eq!(rows.iter().filter(|r| r.waiting).map(|r| &r.name).collect::<Vec<_>>(), [&st.name]);
    let r1 = faces::take_in(&n, &rows).unwrap();
    let rows = faces::status(&n, &now);
    let me = rows.iter().find(|r| r.name == st.name).unwrap();
    assert!(me.picture == faces::Picture::Own && !me.waiting && me.face == faces::Face::Random);
    let r2 = write::put(&p, faces::faces(&n, &rows).unwrap(), "faces").unwrap();
    let w2 = World::load(p.clone());
    let rows = faces::status(&w2, &now);
    assert_eq!(rows.iter().find(|r| r.name == st.name).unwrap().face, faces::Face::Picture);
    assert!(faces::faces(&w2, &rows).unwrap().is_empty());
    assert_eq!(w2.people.len(), w.people.len());
    for r in rows.iter().filter(|r| r.picture != faces::Picture::Own) {
        assert!(!faces::lenders(&w2, &rows, r).is_empty(), "nobody can stand in for {}", r.name);
    }
    let gone = rows.iter().find(|r| r.picture == faces::Picture::StandIn).unwrap().clone();
    let from = faces::lenders(&w2, &rows, &gone)[0].clone();
    let r3 = faces::stand_in(&w2, &gone, &from).unwrap();
    let row = faces::status(&w2, &now).into_iter().find(|r| r.name == gone.name).unwrap();
    assert_eq!(row.picture, faces::Picture::StandIn);

    // undoing out of order is refused where files overlap, and in order gives every byte back
    for r in [&r3, &r2, &r1, &rec] {
        undo(&p, r).unwrap();
    }
    let end = all(&root);
    assert_eq!(start.len(), end.len());
    for (k, v) in &start {
        assert!(end[k] == *v, "{k} is not as it was");
    }
    let _ = std::fs::remove_dir_all(&p.portraits.dump_path);
}

/// A whole title set: built, written, reworded, written again, and both undone to the last byte. LR_TEST_MOD and LR_TEST_WORKSPACE
/// name copies; the workspace has to be a Git folder, and the mod's copy one on a branch the builders accept.
#[test]
#[ignore]
fn title_set_and_back() {
    use lrt_core::{setbuild, setdraft::{Draft, Stock}};
    let at = |n: &str| std::path::PathBuf::from(std::env::var(n).unwrap_or_else(|_| panic!("{n} names a copy")));
    let (root, ws) = (at("LR_TEST_MOD"), at("LR_TEST_WORKSPACE"));
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let mut p = Project::load(&home.join("projects/lux_renata.json")).unwrap();
    assert!(p.mod_path != root && p.workspace.canonicalize().unwrap() != ws.canonicalize().unwrap(), "these must be copies");
    p.set_wizard.said_mod = p.mod_path.to_string_lossy().replace('\\', "/");
    p.set_wizard.said_workspace = "E:/Lux Renata Backup/Lux Renata 936".into();
    (p.mod_path, p.workspace) = (root.clone(), ws.clone());
    p.backups = root.parent().unwrap().join("backups_set").to_string_lossy().into_owned();
    let all = || -> BTreeMap<String, Vec<u8>> {
        let mut v = BTreeMap::new();
        for (r, ds) in [(&root, &["common", "events", "gui", "history", "localization", "map_data"][..]), (&ws, &["tools", "title_history_editor", "title_set_app"][..])] {
            for f in ds.iter().flat_map(|d| walkdir::WalkDir::new(r.join(d)).into_iter().flatten()).filter(|e| e.file_type().is_file()) {
                v.insert(f.path().to_string_lossy().into_owned(), std::fs::read(f.path()).unwrap());
            }
        }
        v
    };
    let start = all();
    let mut d: Draft = serde_json::from_str(include_str!("set.json")).unwrap();
    let mut done = Vec::new();
    for round in 0..2 {
        let w = World::load(p.clone());
        let st = Stock::load(&w);
        if round == 1 {
            assert!(w.title(&d.crown_key()).is_some());
            d.kingdoms[0].lore = "Its bishops sat at Faras, and the eparch kept the keys of the river.".into();
        }
        let b = setbuild::build(&w, &st, &d, &|x| eprintln!("{round} {x}")).unwrap();
        assert!(b.stops.is_empty(), "{:?}", b.stops);
        assert!(b.new_faults.iter().all(|i| i.level == "info"), "{:?}", b.new_faults.iter().map(|i| &i.text).collect::<Vec<_>>());
        eprintln!("round {round}: {} files: {:?}", b.files.len(), b.files.iter().take(if round == 1 { 20 } else { 0 }).map(|f| &f.path).collect::<Vec<_>>());
        done.push(setbuild::apply(&p, &d, &b).unwrap());
    }
    let w = World::load(p.clone());
    let lore = all().into_iter().any(|(f, b)| f.contains("LR_title_lore_l_english") && String::from_utf8_lossy(&b).contains("kept the keys of the river"));
    assert!(lore && w.title("k_wztest_nobadia").is_some());
    for r in done.iter().rev() {
        undo(&p, r).unwrap();
    }
    let end = all();
    assert_eq!(start.keys().collect::<Vec<_>>(), end.keys().collect::<Vec<_>>());
    assert!(start.iter().all(|(f, b)| end[f] == *b));
}

/// Provinces: a border moved, a barony cut out, one taken in from a picture, a road cut; written, read back, undone.
#[test]
#[ignore]
fn provinces_and_back() {
    use lrt_core::land::{self, Land, Over};
    let root = std::path::PathBuf::from(std::env::var("LR_TEST_MOD").expect("LR_TEST_MOD names a copy of the mod"));
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let mut p = Project::load(&home.join("projects/lux_renata.json")).unwrap();
    assert_ne!(p.mod_path, root, "this must be a copy");
    p.mod_path = root.clone();
    p.backups = root.parent().unwrap().join("backups_land").to_string_lossy().into_owned();
    let all = || -> BTreeMap<String, Vec<u8>> {
        ["common", "history", "localization", "map_data", "gfx/map/map_object_data"]
            .iter()
            .flat_map(|d| walkdir::WalkDir::new(root.join(d)).into_iter().flatten())
            .filter(|e| e.file_type().is_file())
            .map(|e| (e.path().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()))
            .collect()
    };
    let start = all();
    let w = World::load(p.clone());
    let mut l = Land::load(&w).unwrap();
    let before = l.faults(&w).len();
    // Rome's county and a neighbour: cut one province in two, and push its border over the one beside it
    let id = w.title("b_ostia").unwrap().province.unwrap() as u16;
    let c = l.stat[id as usize].centre();
    let v = l.side(id, (c.0 - 60., c.1 - 3.), (c.0 + 60., c.1 + 3.)).unwrap();
    let (a, _) = l.make(&w, v, "Cut").unwrap();
    {
        let m = l.made.get_mut(&a).unwrap();
        (m.key, m.name, m.holding) = ("b_toolkit_test_a".into(), "Tëst A".into(), "castle_holding".into());
        assert_eq!(m.from, id);
    }
    // the second one comes back from "Photoshop" as a layer in a colour nobody uses
    let big = (1..l.first).filter(|i| l.provs[*i as usize].county.is_some() && l.county(&w, *i) != l.county(&w, id)).max_by_key(|i| l.stat[*i as usize].n).unwrap();
    let q = l.stat[big as usize].centre();
    let mut g = paint::Grid::<[u8; 4]>::new(l.w, l.h);
    for y in 0..14usize {
        for x in 0..14usize {
            g.v[(q.1 as usize + y) * l.w + q.0 as usize + x] = [3, 251, 7, 255];
        }
    }
    let f = root.parent().unwrap().join("layer.png");
    paint::write_png(&f, &g).unwrap();
    let (_, said) = l.take(&w, &f).unwrap();
    assert!(said.len() == 1 && l.made.len() == 2, "{said:?}");
    let b = *l.made.keys().last().unwrap();
    {
        let m = l.made.get_mut(&b).unwrap();
        (m.key, m.name) = ("b_toolkit_test_b".into(), "Test B".into());
    }
    // a brush across the steps of a land road cuts it
    let road = (2105u16, 13580u16);
    let (r, s) = (l.stat[road.0 as usize].area, l.stat[road.1 as usize].area);
    let other = l.provs.iter().enumerate().find(|(i, x)| x.kind == land::Kind::Land && x.county.is_some() && *i != road.0 as usize && *i != road.1 as usize && l.stat[*i].n > 300).unwrap().0 as u16;
    for i in 0..l.px.len() {
        let (x, y) = ((i % l.w) as i64, (i / l.w) as i64);
        if l.px[i] == road.0 && x >= r[0] as i64 && (-1..=1).any(|dx| (-1..=1).any(|dy| l.at(x + dx, y + dy) == Some(road.1))) {
            l.dab((x as f32 + 0.5, y as f32 + 0.5), (x as f32 + 0.5, y as f32 + 0.5), 0.6, other, Over::Province(road.0));
        }
    }
    l.done("road");
    let _ = s;
    let n = l.check(&w, false);
    assert!(n.iter().any(|n| n.stop && n.text.contains("The road")), "{n:?}");
    assert!(!l.plan(&w, false).unwrap().stops.is_empty());
    let plan = l.plan(&w, true).unwrap();
    assert!(plan.stops.is_empty(), "{:?}", plan.stops);
    assert!(plan.new_faults.iter().all(|i| i.level == "info"), "{:?}", plan.new_faults.iter().map(|i| &i.text).collect::<Vec<_>>());
    eprintln!("{:?}\n{:?}", plan.notes, plan.files.iter().map(|f| (&f.path, f.before.as_ref().map(|b| b.len()), f.after.len())).collect::<Vec<_>>());
    let rec = land::apply(&p, "test", &plan).unwrap();
    // as the game will read it
    let w2 = World::load(p.clone());
    let l2 = Land::load(&w2).unwrap();
    assert_eq!(l2.first, l.first + 2);
    assert!(l2.base == l.px, "the map read back is not the map painted");
    assert_eq!(l2.provs[a as usize].terrain, l.made[&a].terrain);
    assert_eq!(l2.faults(&w2).len(), before, "{:?}", l2.faults(&w2).iter().map(|n| &n.text).collect::<Vec<_>>());
    assert_eq!(w2.name("b_toolkit_test_a"), "Tëst A");
    // the map painted elsewhere in the meantime is not written over
    assert!(l.plan(&w, true).is_err());
    undo(&p, &rec).unwrap();
    let end = all();
    assert!(start.keys().eq(end.keys()) && start.iter().all(|(f, b)| end[f] == *b));
}

/// Changes of every kind in a copy of the timeline's folder, through the real builder; only reads the mod.
#[test]
#[ignore]
fn lore_and_back() {
    use loreedit::*;
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let mut p = Project::load(&home.join("projects/lux_renata.json")).unwrap();
    let t = std::env::temp_dir().join(format!("lr_lore_test_{}", std::process::id()));
    let (here, real) = (t.join("tools/lore_timeline"), p.data("tools/lore_timeline"));
    std::fs::create_dir_all(&here).unwrap();
    for f in std::fs::read_dir(&real).unwrap().flatten().filter(|f| f.path().is_file()) {
        std::fs::copy(f.path(), here.join(f.file_name())).unwrap();
    }
    let all = || -> BTreeMap<String, Vec<u8>> { std::fs::read_dir(&here).unwrap().flatten().map(|f| (f.file_name().to_string_lossy().into_owned(), std::fs::read(f.path()).unwrap())).collect() };
    (p.workspace, p.home, p.backups) = (t.clone(), t.join("home"), t.join("backups").to_string_lossy().into_owned());
    let w = World::load(p.clone());
    // the timeline as the builder makes it today, so that undo has one fixed point to come back to
    let first = build(&w, &[]).unwrap();
    if !first.files.is_empty() {
        apply(&p, &first).unwrap();
    }
    assert!(build(&w, &[]).unwrap().files.is_empty(), "a second look changes nothing");
    let start = all();
    let b = Book::load(&p).unwrap();
    assert!(b.shut.is_none());
    let mut v = Vec::new();
    let mut change = |id: &str, f: &dyn Fn(&mut Form)| {
        let mut x = b.edit(id).unwrap();
        f(x.now.as_mut().unwrap());
        keep(&mut v, x);
    };
    let plain = b.entries.iter().find(|e| !e.text.is_empty() && e.original.is_none() && !e.found.is_empty()).unwrap();
    let hit = [plain.found[0].kind.clone(), plain.found[0].key.clone()];
    // every field of an entry nobody had touched, moved by sixty years
    change(&plain.id, &|f| {
        f.year += 60;
        (f.title, f.summary) = ("Tëst \"title\"".into(), "One </script> line.  Two\nlines.".into());
        f.regions = vec!["Italia".into(), "Persia".into()];
        f.replaces = Some(vec!["kat-0002".into()]);
        f.links = vec![["title".into(), "k_warlord_dumnonia".into()], ["event".into(), "LR_1020.0001".into()]];
        f.not = vec![hit.clone()];
    });
    // one that was written by hand, back to the document
    let hand = b.entries.iter().find(|e| e.original.is_some()).unwrap();
    change(&hand.id, &|f| {
        let o = hand.original.clone().unwrap();
        (f.title, f.summary) = (o.title, o.summary);
    });
    // a guess confirmed, another refused
    let guess: Vec<_> = b.entries.iter().filter(|e| !e.decided && !e.replaces.is_empty()).collect();
    change(&guess[0].id, &|f| f.replaces = Some(guess[0].replaces.clone()));
    change(&guess[1].id, &|f| f.replaces = Some(vec![]));
    change("kat-0100", &|f| f.aside = "The team wrote it anew.".into());
    change("egy-03", &|f| (f.summary, f.draft) = ("Another text.".into(), true));
    let mut n = b.new_entry(&v, "team", 1019);
    {
        let f = n.now.as_mut().unwrap();
        (f.title, f.summary, f.replaces) = ("A new one".into(), "It has happened.".into(), Some(vec!["kat-0821".into()]));
    }
    v.push(n.clone());
    v.push(Edit { now: None, ..b.edit("egy-15").unwrap() });
    assert!(b.check(&v, Some((&w, &Places::load(&w)))).iter().all(|n| !n.stop), "{:?}", b.check(&v, Some((&w, &Places::load(&w)))));
    save_drafts(&p, &v).unwrap();
    let r = build(&w, &v).unwrap();
    assert_eq!(r.files.len(), 4);
    let rec = apply(&p, &r).unwrap();
    assert!(load_drafts(&p).unwrap().is_empty(), "{:?}", load_drafts(&p).unwrap());
    let c = Book::load(&p).unwrap();
    let e = c.entry(&plain.id).unwrap();
    assert_eq!((e.title.as_str(), e.summary.as_str(), e.real), ("Tëst \"title\"", "One </script> line. Two lines.", plain.real + 60));
    assert!(e.found.iter().any(|t| t.how == "manual" && t.key == "LR_1020.0001" && t.line > 0) && !e.found.iter().any(|t| t.key == hit[1]));
    assert_eq!(e.original.as_ref().unwrap().title, plain.title);
    assert!(c.entry("kat-0002").unwrap().out() && c.entry("kat-0100").unwrap().out() && c.entry("kat-0821").unwrap().replaced_by == ["team-01"]);
    assert!(c.entry("egy-15").is_none() && c.entry(&hand.id).unwrap().original.is_none());
    assert_eq!(c.entries.len(), b.entries.len());
    assert!(c.entries.windows(2).all(|x| x[0].year <= x[1].year));
    // nothing else moved
    let same = |a: &lore::Entry, b: &lore::Entry| Form::of(a) == Form::of(b) && a.text == b.text && a.found.len() == b.found.len();
    let ids: Vec<&str> = v.iter().map(|x| x.id.as_str()).collect();
    for a in b.entries.iter().filter(|a| !ids.contains(&a.id.as_str())) {
        assert!(same(a, c.entry(&a.id).unwrap()), "{}", a.id);
    }
    let html = String::from_utf8(all()["LR_lore_timeline.html"].clone()).unwrap();
    assert!(html.contains("One <\\/script> line.") && html.contains("A new one"));
    // all of it taken back by editing leaves the two files as they were, but for the place of a row in the list
    let mut back: Vec<Edit> = v.iter().filter(|x| x.now.is_some() && x.was.is_some()).map(|x| Edit { was: c.edit(&x.id).unwrap().was, now: x.was.clone(), ..x.clone() }).collect();
    back.push(Edit { now: None, ..c.edit("team-01").unwrap() });
    let r2 = build(&w, &back).unwrap();
    let rec2 = apply(&p, &r2).unwrap();
    let json = |b: &[u8]| -> serde_json::Value { serde_json::from_slice(b).unwrap() };
    let (mut x, y) = (json(&start["lore_overrides.json"]), json(&all()["lore_overrides.json"]));
    x.sort_all_objects();
    let mut y = y;
    y.sort_all_objects();
    // the row that had gone back to the document is made anew, and finds the same entry by a few more of its first words
    let (s0, s1) = (x[&hand.id]["starts"].as_str().unwrap().to_string(), y[&hand.id]["starts"].as_str().unwrap().to_string());
    assert!(s1.starts_with(&s0) && hand.text.starts_with(&s1));
    y[&hand.id]["starts"] = s0.into();
    for (k, v) in x.as_object().unwrap() {
        assert!(y[k] == *v, "{k}: {v} became {}", y[k]);
    }
    assert_eq!(x.as_object().unwrap().len(), y.as_object().unwrap().len());
    undo(&p, &rec2).unwrap();
    undo(&p, &rec).unwrap();
    assert!(start == all(), "undo puts every byte back");
    std::fs::remove_dir_all(&t).unwrap();
}

/// Lore texts of every kind in a copy of the mod and of the tools that write them, through those tools, and back.
#[test]
#[ignore]
fn texts_and_back() {
    use loretext::*;
    let root = std::path::PathBuf::from(std::env::var("LR_TEST_MOD").expect("LR_TEST_MOD names a copy of the mod"));
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let mut p = Project::load(&home.join("projects/lux_renata.json")).unwrap();
    assert_ne!(p.mod_path, root, "this must be a copy");
    let t = std::env::temp_dir().join(format!("lr_texts_test_{}", std::process::id()));
    for d in ["tools/title_lore", "tools/lore_tab", "tools/culture_lore", "tools/monuments", "tools/new_sets", "tools/start_1076", "tools/city_districts", "tools/british_spelling"] {
        for (rel, f) in ["py", "txt", "json"].iter().flat_map(|e| parse::files(&p.workspace, d, e)) {
            let to = t.join(rel);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(f, to).unwrap();
        }
    }
    (p.mod_path, p.workspace, p.home, p.backups) = (root.clone(), t.clone(), t.join("home"), t.join("backups").to_string_lossy().into_owned());
    let all = || -> BTreeMap<String, Vec<u8>> {
        let mut v: Vec<_> = parse::files(&root, "localization/english", "yml");
        v.extend(parse::files(&root, "common/customizable_localization", "txt"));
        v.extend(["py", "txt", "json"].iter().flat_map(|e| parse::files(&t, "tools", e)));
        v.into_iter().map(|(r, f)| (r, std::fs::read(f).unwrap())).collect()
    };
    let start = all();
    let w = World::load(p.clone());
    let x = Texts::load(&w).unwrap();
    let mut v = Vec::new();
    let add = |v: &mut Vec<Edit>, k: &str, now: String| keep(v, Edit { key: k.into(), was: x.get(k).map_or(String::new(), |t| t.raw.clone()), now });
    // every text of the kinds that have a tool, at once: apostrophes, line breaks, letters beyond ASCII
    for (i, k) in x.kinds.iter().enumerate().filter(|(_, k)| !k.wired.is_empty()) {
        for y in x.all.iter().filter(|y| y.kind == i && points(&y.raw).is_none() && !y.raw.contains(" -")) {
            add(&mut v, &y.key, format!("The king's own {} Öhrid", y.raw) + if k.wired == "title_line" || y.key.ends_with("_short") { "" } else { "\\n\\nAnd he said 'yes'." });
        }
    }
    for y in x.all.iter().filter(|y| x.kinds[y.kind].wired.is_empty()) {
        assert!(x.edit(&y.key, &to_eye(&y.raw)).now == y.raw || y.raw.contains('\t'), "{}", y.key);
    }
    let many = v.len();
    assert!(many > 300, "{many}");
    add(&mut v, "building_type_MA_belfort_desc", "The belfry's bells.".into());
    add(&mut v, "bookmark_1076_alexander_desc", "He's in Rome.\\n\\nHe stays.".into());
    // new ones and one that goes
    let held = x.missing(&w, &history::State::at(&w, p.main_start()), 0);
    add(&mut v, &held[0].0, "A new line.".into());
    add(&mut v, "LR_lore_bodpa_short", "The people of the high plateau.".into());
    add(&mut v, "LR_lore_bodpa_long", "One.\\n\\nTwo.".into());
    let gone = x.all.iter().find(|y| x.kinds[y.kind].wired == "title_line" && y.raw.contains(" -")).unwrap().key.clone();
    add(&mut v, &gone, String::new());
    let c = x.check(&w, &v);
    assert!(c.iter().all(|n| !n.stop), "{:?}", c.iter().filter(|n| n.stop).collect::<Vec<_>>());
    let b = build(&w, &x, &v).unwrap();
    let left: Vec<_> = b.notes.iter().filter(|n| n.text.contains("safely")).collect();
    assert!(left.is_empty(), "{left:?}");
    save_drafts(&p, &v).unwrap();
    let rec = apply(&p, &b).unwrap();
    assert!(load_drafts(&p).unwrap().is_empty());
    let w2 = World::load(p.clone());
    let y = Texts::load(&w2).unwrap();
    for e in &v {
        assert_eq!(y.get(&e.key).map_or("", |t| t.raw.as_str()), e.now, "{}", e.key);
    }
    let changed: std::collections::BTreeSet<&str> = v.iter().map(|e| e.key.as_str()).collect();
    for o in x.all.iter().filter(|o| !changed.contains(o.key.as_str())) {
        assert_eq!(y.get(&o.key).map(|t| &t.raw), Some(&o.raw), "{}", o.key);
    }
    let text = |f: &str| String::from_utf8(all()[f].clone()).unwrap();
    assert!(text("tools/title_lore/set_kingdoms.txt").contains("k_diocese_asia: The king's own Five hundred cities"));
    assert!(text("tools/new_sets/table.py").contains(r"The king\'s own The amber of Sambia"));
    assert!(text("tools/monuments/monuments_west.txt").contains("|The belfry's bells.\n") || text("tools/monuments/monuments_west.txt").contains("|The belfry's bells.\r\n"));
    let list = text("common/customizable_localization/LR_title_lore_custom_loc.txt");
    assert!(list.contains(&format!("localization_key = {}\r\n", held[0].0)) && !list.contains(&format!("localization_key = {gone}\r\n")));
    assert!(text("common/customizable_localization/LR_culture_lore_custom_loc.txt").matches("culture:bodpa").count() == 2);
    // a second time there is nothing left to do, and a text somebody else touched is seen
    assert!(build(&w2, &y, &v).is_err());
    undo(&p, &rec).unwrap();
    let end = all();
    assert!(start.keys().eq(end.keys()) && start.iter().all(|(f, b)| end[f] == *b), "undo puts every byte back");
    // and back again by editing: the game's texts read as before
    let back: Vec<Edit> = v.iter().map(|e| Edit { key: e.key.clone(), was: e.now.clone(), now: e.was.clone() }).collect();
    apply(&p, &build(&w, &x, &v).unwrap()).unwrap();
    let r = apply(&p, &build(&w2, &y, &back).unwrap()).unwrap();
    let z = Texts::load(&World::load(p.clone())).unwrap();
    assert!(x.all.iter().all(|o| z.get(&o.key).map(|t| &t.raw) == Some(&o.raw)) && x.all.len() == z.all.len());
    assert!(all()["tools/new_sets/table.py"] != Vec::<u8>::new() && !r.files.is_empty());
    std::fs::remove_dir_all(&t).unwrap();
}

/// Tab and Start button pictures: how today's were made is known, new ones are written, read back and undone to the last byte.
/// LR_TEST_MOD and LR_TEST_WORKSPACE name copies.
#[test]
#[ignore]
fn pictures_and_back() {
    use tabs::{BOTH, Has};
    let root = std::path::PathBuf::from(std::env::var("LR_TEST_MOD").expect("LR_TEST_MOD names a copy of the mod"));
    let ws = std::path::PathBuf::from(std::env::var("LR_TEST_WORKSPACE").expect("LR_TEST_WORKSPACE names a copy of the workspace"));
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let mut p = Project::load(&home.join("projects/lux_renata.json")).unwrap();
    assert_ne!(p.mod_path, root, "this must be a copy");
    p.mod_path = root.clone();
    let mut r = tabs::load(&p).unwrap();
    p.workspace = ws.clone();
    p.backups = "backups_pictures".into();
    let l = p.bookmark_pictures.clone();
    let all = || -> BTreeMap<String, Vec<u8>> { [&l.tab.folder, &l.button.folder].iter().flat_map(|d| ["dds", "tmp_write"].into_iter().flat_map(|x| parse::files(&root, d, x))).map(|(r, p)| (r, std::fs::read(p).unwrap())).collect() };
    // one live bookmark without any picture
    let bare = "bm_LI_exiles_west";
    for k in BOTH {
        std::fs::remove_file(root.join(k.of(&l).file(bare))).unwrap_or(());
    }
    let start = all();
    let w = World::load(p.clone());
    let list = cards::list(&w);
    let s = tabs::Shop::open(&p).unwrap();
    assert!(s.sources.len() > 60 && s.sources.iter().filter(|x| x.path.contains("romanticism")).all(|x| !x.credit.is_empty() || x.name.starts_with("li_")), "{:?}", s.sources);
    let rows = tabs::status(&w, &s, &list, &r);
    for x in rows.iter().filter(|x| r.get(&x.key).is_some_and(|r| r.as_it_was)) {
        assert!(x.tab == Has::Same && x.button == Has::Same && !x.waits(), "{x:?}");
        assert!(x.twins.is_empty());
    }
    let b = rows.iter().find(|x| x.key == bare).unwrap();
    assert!(b.tab == Has::Missing && b.button == Has::Missing && !b.waits());
    assert!(suggest_names(&w).contains(bare));

    // every one in the shape of the screen, and the bare one from a new painting
    let own = root.parent().unwrap().join("my picture.png");
    let g: paint::Rgba = paint::Grid { w: 900, h: 700, v: (0..900 * 700).map(|i| [(i % 900 / 4) as u8, (i / 900 / 3) as u8, 90, 255]).collect() };
    paint::write_png(&own, &g).unwrap();
    assert!(tabs::add_painting(&p, &own, "My sea", "", "x", "").is_err());
    let n = tabs::add_painting(&p, &own, "My sea", "Me | myself, The Sea (2027)", "CC0", "here").unwrap();
    assert!(tabs::add_painting(&p, &own, "my_sea", "Me", "CC0", "").is_err());
    let found = tabs::paintings(&p).into_iter().find(|x| x.path == n.path).unwrap();
    assert_eq!(found.credit, "Me   myself, The Sea (2027). CC0");
    assert_eq!(tabs::size_of(&tabs::place(&p, &n.path)).unwrap(), [900, 700]);
    r.insert(bare.into(), tabs::first(&l, &n.path, [900, 700]));
    for x in r.values_mut() {
        let z = tabs::size_of(&tabs::place(&p, &x.painting)).unwrap();
        x.as_it_was = false;
        for k in BOTH {
            let c = k.cut_mut(x);
            *c = tabs::right(z, *c, k.of(&l).aspect());
        }
    }
    let s = tabs::Shop::open(&p).unwrap();
    let keys: Vec<String> = tabs::status(&w, &s, &list, &r).iter().filter(|x| x.waits()).map(|x| x.key.clone()).collect();
    assert_eq!(keys.len(), r.len());
    let rec = tabs::write(&w, &s, &list, &r, &keys).unwrap();
    assert_eq!(rec.files.len(), 2 * r.len());
    for x in tabs::status(&w, &s, &list, &r).iter().filter(|x| x.painting.is_some()) {
        assert!(x.tab == Has::Same && x.button == Has::Same && x.narrow == [0, 0], "{x:?}");
    }
    for (f, b) in all() {
        let g = paint::decode_dds(&b).unwrap();
        if start.get(&f) != Some(&b) {
            assert!(keys.iter().any(|k| f.ends_with(&format!("/{k}.dds"))), "{f}");
            assert_eq!([g.w, g.h], if f.starts_with(&l.tab.folder) { l.tab.size } else { l.button.size });
        }
    }
    assert!(tabs::write(&w, &s, &list, &r, &keys).is_err(), "nothing was left to write");
    // the smallest move is noticed
    let k = &keys[3];
    let x = r.get_mut(k).unwrap();
    (x.tab[0], x.tab[2]) = (x.tab[0] * 0.999 + 0.0005, x.tab[2] * 0.999 + 0.0005);
    let row = tabs::status(&w, &s, &list, &r).into_iter().find(|x| x.key == *k).unwrap();
    assert!(row.tab == Has::Waits && row.button == Has::Same, "{row:?}");
    let two = tabs::write(&w, &s, &list, &r, &[k.clone()]).unwrap();
    assert_eq!(two.files.len(), 1);
    assert!(tabs::write(&w, &s, &list, &r, &["bm_none".into()]).is_err());
    assert!(undo(&p, &rec).is_err(), "the later write has to go first");
    undo(&p, &two).unwrap();
    undo(&p, &rec).unwrap();
    assert!(all() == start, "not as it was");
}
fn suggest_names(w: &World) -> String {
    let f = suggest::Facts { issues: &[], sets: &sets::report(w, None), vanilla: &vanilla::report(w), lore: &[], ideas: &[], log: &[] };
    suggest::run(w, &f).iter().map(|s| format!("{} {}\n", s.text, s.because)).collect()
}

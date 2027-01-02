//! What to do next, worked out from everything the toolkit knows. Every line says what it rests on.
use crate::{World, checks::Issue, errors::Group, lore, sets, vanilla};
use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Suggestion {
    /// 3 first
    pub urgency: u8,
    pub area: &'static str,
    pub text: String,
    pub because: String,
    /// Title, bookmark date or check to open.
    pub go: String,
}

pub struct Facts<'a> {
    pub issues: &'a [Issue],
    pub sets: &'a sets::Report,
    pub vanilla: &'a vanilla::Report,
    pub lore: &'a [lore::Entry],
    pub ideas: &'a [lore::Idea],
    pub log: &'a [Group],
}

pub fn run(w: &World, f: &Facts) -> Vec<Suggestion> {
    let mut v = Vec::new();
    let mut add = |urgency, area, text: String, because: String, go: &str| v.push(Suggestion { urgency, area, text, because, go: go.into() });
    let mut kinds: std::collections::BTreeMap<&str, (usize, &Issue)> = Default::default();
    for i in f.issues.iter().filter(|i| i.level == "error") {
        kinds.entry(i.kind).or_insert((0, i)).0 += 1;
    }
    for (k, (n, i)) in kinds {
        let live = k.starts_with("start_") || k == "braces" || k == "county_holder_zero";
        add(if live { 3 } else { 2 }, "History", format!("Fix {n} of: {}", crate::checks::about(k)), format!("for example {} ({}) at {}", i.key, i.text, i.place), k);
    }
    for (name, all, _, made, none) in &f.vanilla.starts {
        if *none > 0 && *none < all / 2 {
            add(2, "History", format!("{none} counties have no holder at {name}"), format!("{all} counties checked"), name);
        }
        if *made * 100 > all * 25 {
            add(1, "History", format!("{}% of the counties at {name} are held by made-up lords", made * 100 / all), "holders whose file is among the filler paths of the project".into(), name);
        }
    }
    if let Some(r) = f.vanilla.rows.iter().filter(|r| r.at_start && !r.title.starts_with("c_")).max_by(|a, b| crate::world::tier(&a.title).cmp(&crate::world::tier(&b.title)).then(a.vanilla.cmp(&b.vanilla))) {
        let n = f.vanilla.rows.iter().filter(|r| r.at_start).count();
        add(1, "Base game", format!("{n} titles are held at the main start by a base game character; the highest is {} ({})", r.name, r.title), "same name and birth as in the base game's history".into(), &r.title);
    }
    for s in &f.sets.sets {
        if s.complete_percent < 60. {
            add(1, "Title sets", format!("{}: {:.0}% complete", s.name, s.complete_percent), format!("{} names, {} arms, {} lore lines for {} titles", s.with_name, s.with_arms, s.with_lore, s.titles.iter().sum::<usize>()), &s.key);
        }
        let n: usize = s.titles.iter().sum();
        if n >= 8 && s.clones * 100 > n * 40 {
            add(1, "Title sets", format!("{}: {} of {n} titles repeat the land of a title in another layout", s.name, s.clones), "exactly the same counties at the same rank".into(), &s.key);
        }
    }
    if !f.sets.uncovered.is_empty() {
        add(1, "Title sets", format!("{} counties lie in no set", f.sets.uncovered.len()), format!("of {} on the map; the first is {}", f.sets.land, f.sets.uncovered[0]), &f.sets.uncovered[0]);
    }
    for i in f.ideas.iter().take(3) {
        add(1, "Bookmarks", format!("A start in {}", i.label), format!("{}; {} of {} counties have a holder", i.why, i.held, i.counties), &i.date);
    }
    let p = w.project();
    let bare: Vec<String> = crate::cards::list(w).into_iter().filter(|c| !c.off && crate::tabs::BOTH.iter().any(|k| !p.mod_path.join(k.of(&p.bookmark_pictures).file(&c.key)).is_file())).map(|c| c.key).collect();
    if let Some(k) = bare.first() {
        add(2, "Bookmarks", format!("{} without a picture on the tab or the Start button", if bare.len() == 1 { "One bookmark is".into() } else { format!("{} bookmarks are", bare.len()) }), format!("for example {k}"), k);
    }
    let mut untold: std::collections::BTreeMap<&str, usize> = Default::default();
    for e in f.lore.iter().filter(|e| e.untold) {
        *untold.entry(&e.era).or_default() += 1;
    }
    if let Some((era, n)) = untold.iter().max_by_key(|x| x.1) {
        add(1, "Lore", format!("{n} lore entries of the age '{era}' are told nowhere in the mod"), "the timeline found no text, title or event that matches them".into(), era);
    }
    for g in f.log.iter().take(3).filter(|g| g.count >= 20) {
        add(2, "Errors", format!("One fault makes {} lines of the last error log", g.count), g.first.chars().take(160).collect(), &g.pattern);
    }
    if let Some((y, _, _, _)) = f.vanilla.centuries.iter().filter(|c| c.1 * 2 < f.sets.land && c.0 > p.main_start().0 - 1500).max_by_key(|c| c.0) {
        add(1, "History", format!("Around {} less than half of the counties have a holder", p.calendar.label(*y)), "title history read at the turn of each century".into(), &format!("{y}.1.1"));
    }
    v.sort_by_key(|s| std::cmp::Reverse(s.urgency));
    v
}

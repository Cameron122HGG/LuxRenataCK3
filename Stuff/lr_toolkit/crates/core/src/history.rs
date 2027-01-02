//! Who holds what, who answers to whom and what is de jure under what, at any date.
use crate::{Date, Map, World, world::tier};
use serde::{Deserialize, Serialize};

pub struct State {
    pub date: Date,
    /// By title index. Holders are interned: see `who`.
    pub holder: Vec<Option<u32>>,
    pub liege: Vec<Option<u32>>,
    /// The latest liege entry says 0 (or there is none).
    pub de_jure: Vec<Option<u32>>,
    pub government: Vec<Option<String>>,
    pub who: Vec<String>,
    pub who_ix: Map<String, u32>,
    /// Titles of each holder, highest rank first; one rank keeps history's order.
    pub held: Vec<Vec<u32>>,
}

/// Borders moved by hand on top of history: title -> new de jure liege ("" for none).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Shift {
    pub name: String,
    pub date: String,
    #[serde(default)]
    pub note: String,
    pub de_jure: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub holders: std::collections::BTreeMap<String, String>,
}

impl State {
    pub fn at(w: &World, date: Date) -> State {
        State::with(w, date, None)
    }
    pub fn with(w: &World, date: Date, shift: Option<&Shift>) -> State {
        let n = w.titles.len();
        let mut s = State {
            date,
            holder: vec![None; n],
            liege: vec![None; n],
            de_jure: w.titles.iter().map(|t| t.parent).collect(),
            government: vec![None; n],
            who: Vec::new(),
            who_ix: Map::default(),
            held: Vec::new(),
        };
        for &i in &w.hist_order {
            let (mut h, mut l, mut d, mut g) = (None, None, None, None);
            for e in w.hist[i as usize].iter().take_while(|e| e.date <= date) {
                h = e.holder.as_deref().or(h);
                l = e.liege.as_deref().or(l);
                d = e.de_jure.as_deref().or(d);
                g = e.government.as_ref().or(g);
            }
            if let Some(x) = shift.and_then(|s| s.holders.get(&w.titles[i as usize].key)) {
                h = Some(x);
            }
            s.hold(i, h);
            s.liege[i as usize] = l.and_then(|l| w.title_ix.get(l).copied());
            if let Some(d) = d {
                s.de_jure[i as usize] = w.title_ix.get(d).copied();
            }
            s.government[i as usize] = g.cloned();
        }
        if let Some(sh) = shift {
            for (k, v) in &sh.de_jure {
                if let Some(&i) = w.title_ix.get(k) {
                    s.de_jure[i as usize] = w.title_ix.get(v).copied();
                }
            }
        }
        for v in &mut s.held {
            v.sort_by_key(|t| std::cmp::Reverse(tier(&w.titles[*t as usize].key)));
        }
        s
    }
    fn hold(&mut self, title: u32, who: Option<&str>) {
        let Some(h) = who.filter(|h| *h != "0" && !h.is_empty()) else { return };
        let id = *self.who_ix.entry(h.to_string()).or_insert_with(|| {
            self.who.push(h.to_string());
            self.held.push(Vec::new());
            self.who.len() as u32 - 1
        });
        self.holder[title as usize] = Some(id);
        self.held[id as usize].push(title);
    }
    /// The ruler this one answers to. A highest title without a liege means independent.
    pub fn liege_of(&self, c: u32) -> Option<u32> {
        for &t in &self.held[c as usize] {
            let l = self.liege[t as usize]?;
            if let Some(h) = self.holder[l as usize].filter(|h| *h != c) {
                return Some(h);
            }
        }
        None
    }
    /// The ruler and everyone above, up to the sovereign.
    pub fn chain(&self, mut c: u32) -> Vec<u32> {
        let mut v = vec![c];
        while let Some(l) = self.liege_of(c) {
            if v.contains(&l) {
                break;
            }
            v.push(l);
            c = l;
        }
        v
    }
    pub fn top(&self, c: u32) -> u32 {
        *self.chain(c).last().unwrap()
    }
    pub fn primary(&self, c: u32) -> Option<u32> {
        self.held[c as usize].first().copied()
    }
    /// Counties under each ruler, vassals included.
    pub fn realms(&self, w: &World) -> Vec<Vec<u32>> {
        let mut r = vec![Vec::new(); self.who.len()];
        for c in w.counties() {
            if let Some(h) = self.holder[c as usize] {
                self.chain(h).into_iter().for_each(|x| r[x as usize].push(c));
            }
        }
        r
    }
    /// The de jure title of a rank over this one. Skipped ranks are passed over.
    pub fn over(&self, w: &World, t: u32, want: usize) -> Option<u32> {
        let mut c = t;
        for _ in 0..8 {
            c = self.de_jure[c as usize]?;
            let r = tier(&w.titles[c as usize].key);
            if r == want {
                return Some(c);
            }
            if r > want {
                return None;
            }
        }
        None
    }
}

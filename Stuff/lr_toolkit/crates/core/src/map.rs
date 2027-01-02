//! The province picture as county numbers, with centres, sizes and neighbours.
use crate::{Map, Set, World, parse};
use rayon::prelude::*;

pub const WASTE: u16 = u16::MAX;

pub struct Raster {
    pub w: usize,
    pub h: usize,
    /// 0 is water, WASTE is land without a county, else position in `counties` + 1.
    pub px: Vec<u16>,
    pub counties: Vec<u32>,
    /// By position in `counties`.
    pub centre: Vec<(f32, f32)>,
    pub area: Vec<u32>,
    pub near: Vec<Vec<u16>>,
    pub slot: Map<u32, u16>,
}

impl Raster {
    pub fn load(w: &World) -> Result<Raster, String> {
        let root = &w.project().mod_path;
        let (wd, ht, ch, buf) = crate::paint::read_png(&root.join("map_data/provinces.png"))?;

        let counties = w.counties();
        if counties.len() >= WASTE as usize {
            return Err("more counties than the map format holds".into());
        }
        let mut prov: Map<u32, u16> = Map::default();
        for (i, c) in counties.iter().enumerate() {
            for b in &w.titles[*c as usize].children {
                if let Some(p) = w.titles[*b as usize].province {
                    prov.insert(p, i as u16 + 1);
                }
            }
        }
        // water from default.map; any other province without a county is wasteland
        let mut water: Set<u32> = Set::default();
        let dm = parse::read(&root.join("map_data/default.map"));
        for n in &parse::parse(&dm).0 {
            if !matches!(n.key, Some("sea_zones" | "lakes" | "impassable_seas" | "river_provinces")) {
                continue;
            }
            let v: Vec<u32> = n.block().into_iter().flatten().filter_map(|x| x.str()?.parse().ok()).collect();
            if n.tag.is_some_and(|t| t.eq_ignore_ascii_case("range")) && v.len() == 2 { water.extend(v[0]..=v[1]) } else { water.extend(v) }
        }
        let mut table = vec![0u16; 1 << 24];
        for l in parse::read(&root.join("map_data/definition.csv")).lines() {
            let f: Vec<u32> = l.split(';').take(4).filter_map(|x| x.trim().parse().ok()).collect();
            if let [id, r, g, b] = f[..] {
                if id > 0 && r < 256 && g < 256 && b < 256 {
                    table[(r << 16 | g << 8 | b) as usize] = prov.get(&id).copied().unwrap_or(if water.contains(&id) { 0 } else { WASTE });
                }
            }
        }
        let px: Vec<u16> = buf.par_chunks_exact(ch).with_min_len(1 << 16).map(|p| table[(p[0] as usize) << 16 | (p[1] as usize) << 8 | p[2] as usize]).collect();

        let n = counties.len();
        type Acc = (Vec<(u64, u64, u32)>, Set<(u16, u16)>);
        let land = |v: u16| v != 0 && v != WASTE;
        let (sum, pairs): Acc = (0..ht)
            .into_par_iter()
            .fold(
                || (vec![(0, 0, 0); n], Set::default()),
                |mut a: Acc, y| {
                    for x in 0..wd {
                        let v = px[y * wd + x];
                        if !land(v) {
                            continue;
                        }
                        let s = &mut a.0[v as usize - 1];
                        *s = (s.0 + x as u64, s.1 + y as u64, s.2 + 1);
                        for o in [(x + 1 < wd).then(|| px[y * wd + x + 1]), (y + 1 < ht).then(|| px[(y + 1) * wd + x])].into_iter().flatten() {
                            if o != v && land(o) {
                                a.1.insert((v.min(o) - 1, v.max(o) - 1));
                            }
                        }
                    }
                    a
                },
            )
            .reduce(
                || (vec![(0, 0, 0); n], Set::default()),
                |mut a, b| {
                    a.0.iter_mut().zip(b.0).for_each(|(p, q)| *p = (p.0 + q.0, p.1 + q.1, p.2 + q.2));
                    a.1.extend(b.1);
                    a
                },
            );
        let mut near = vec![Vec::new(); n];
        for (a, b) in pairs {
            near[a as usize].push(b);
            near[b as usize].push(a);
        }
        let centre = sum.iter().map(|s| if s.2 == 0 { (0., 0.) } else { (s.0 as f32 / s.2 as f32, s.1 as f32 / s.2 as f32) }).collect();
        let slot = counties.iter().enumerate().map(|(i, c)| (*c, i as u16)).collect();
        Ok(Raster { w: wd, h: ht, px, centre, area: sum.iter().map(|s| s.2).collect(), near, slot, counties })
    }
    /// How many separate pieces these counties lie in, each with its counties.
    pub fn pieces(&self, cs: &[u32]) -> Vec<Vec<u32>> {
        let all: Set<u16> = cs.iter().filter_map(|c| self.slot.get(c).copied()).collect();
        let mut left = all.clone();
        let mut out = Vec::new();
        let mut order: Vec<_> = all.iter().copied().collect();
        order.sort();
        for s in order {
            if !left.remove(&s) {
                continue;
            }
            let (mut piece, mut todo) = (Vec::new(), vec![s]);
            while let Some(x) = todo.pop() {
                piece.push(self.counties[x as usize]);
                todo.extend(self.near[x as usize].iter().filter(|y| left.remove(y)));
            }
            out.push(piece);
        }
        out.sort_by_key(|p| std::cmp::Reverse(p.len()));
        out
    }
}

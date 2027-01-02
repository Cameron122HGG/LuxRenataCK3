//! Dates and calendars. A calendar is an offset from the real (CE) year, so any mod's own count works.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{fmt, sync::LazyLock};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Date(pub i32, pub u8, pub u8);

impl serde::Serialize for Date {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl Date {
    pub fn parse(s: &str) -> Option<Date> {
        let mut it = s.trim().split('.');
        let y = it.next()?.parse().ok()?;
        let m = it.next().map_or(Some(1), |x| x.parse().ok())?;
        let d = it.next().map_or(Some(1), |x| x.parse().ok())?;
        (it.next().is_none() && (1..=12).contains(&m) && (1..=31).contains(&d)).then_some(Date(y, m, d))
    }
    /// A full Y.M.D only: how script writes a date key.
    pub fn key(s: &str) -> Option<Date> {
        if !s.as_bytes().first().is_some_and(|c| c.is_ascii_digit() || *c == b'-') || s.bytes().filter(|c| *c == b'.').count() != 2 {
            return None;
        }
        Date::parse(s)
    }
    /// Whole years from `a` to self.
    pub fn years_since(self, a: Date) -> i32 {
        self.0 - a.0 - ((self.1, self.2) < (a.1, a.2)) as i32
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Era {
    pub name: String,
    pub suffix: String,
    /// The real year that is year 1 of this era; negative for BC.
    pub year_one: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Calendar {
    pub name: String,
    /// Added to a CE year. 1 BC is year `offset`, 2 BC `offset - 1`: there is no year 0.
    pub offset: i32,
    #[serde(default)]
    pub others: Vec<Era>,
}

/// Continuous count: 1 BC is 0, 2 BC is -1.
fn astro(y: i32) -> i32 {
    if y < 0 { y + 1 } else { y }
}
fn civil(a: i32) -> i32 {
    if a <= 0 { a - 1 } else { a }
}

impl Calendar {
    /// Real year (negative for BC, never 0) to the mod's year.
    pub fn to_game(&self, real: i32) -> i32 {
        astro(real) + self.offset
    }
    pub fn to_real(&self, game: i32) -> i32 {
        civil(game - self.offset)
    }
    pub fn label(&self, game: i32) -> String {
        let r = self.to_real(game);
        if r < 0 { format!("{} BC", -r) } else { format!("{r} AD") }
    }
    /// The same year in every era the project lists.
    pub fn all(&self, game: i32) -> Vec<(String, String)> {
        let a = game - self.offset;
        let mut v = vec![(self.name.clone(), game.to_string()), ("Real".into(), self.label(game))];
        for e in &self.others {
            let y = a - astro(e.year_one) + 1;
            v.push((e.name.clone(), if y > 0 { format!("{y} {}", e.suffix) } else { "before it began".into() }));
        }
        v
    }
    /// Reads "6066.1.1", "1066 AD", "44 BC" or "AD 1066" into a game date.
    pub fn read(&self, s: &str) -> Option<Date> {
        let u = s.trim().to_uppercase();
        let num: String = u.chars().filter(|c| c.is_ascii_digit()).collect();
        if u.contains("BC") {
            return Some(Date(self.to_game(-num.parse::<i32>().ok().filter(|y| *y > 0)?), 1, 1));
        }
        if u.contains("AD") || u.contains("CE") {
            return Some(Date(self.to_game(num.parse::<i32>().ok().filter(|y| *y > 0)?), 1, 1));
        }
        Date::parse(&u)
    }
}

static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(-?\d{1,5})\.(\d{1,2})\.(\d{1,2})").unwrap());

/// Moves every Y.M.D in script code by `by` years if its year lies in `from..=to`. Comments and quoted text are left alone.
/// The range is what makes a second run harmless: shifted dates fall outside it.
pub fn shift_script(text: &str, by: i32, from: i32, to: i32) -> (String, usize) {
    let mut n = 0;
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let end = crate::parse::code_end(line);
        let (code, rest) = line.split_at(end);
        let mut last = 0;
        for m in DATE.captures_iter(code) {
            let w = m.get(0).unwrap();
            let before = code[..w.start()].bytes().last();
            let after = code.as_bytes().get(w.end());
            let edge = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'.';
            let quoted = code[..w.start()].bytes().filter(|c| *c == b'"').count() % 2 == 1;
            let y: i32 = m[1].parse().unwrap_or(i32::MAX);
            let real = Date::parse(w.as_str()).is_some();
            if quoted || !real || before.is_some_and(edge) || after.is_some_and(|c| edge(*c)) || y < from || y > to {
                continue;
            }
            out.push_str(&code[last..w.start()]);
            // a date written as -221.1.1 means 221 BC: there is no year 0
            out.push_str(&format!("{}.{}.{}", astro(y) + by, &m[2], &m[3]));
            last = w.end();
            n += 1;
        }
        out.push_str(&code[last..]);
        out.push_str(rest);
    }
    (out, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lr() -> Calendar {
        Calendar { name: "LR".into(), offset: 5000, others: vec![Era { name: "AUC".into(), suffix: "AUC".into(), year_one: -753 }] }
    }
    #[test]
    fn no_year_zero() {
        let c = lr();
        assert_eq!(c.to_game(1066), 6066);
        assert_eq!(c.to_game(-1), 5000);
        assert_eq!(c.to_game(-330), 4671); // as the lore timeline counts it
        assert_eq!(c.to_game(-221), 4780);
        for y in [-500, -2, -1, 1, 2, 1066] {
            assert_eq!(c.to_real(c.to_game(y)), y);
        }
        assert_eq!(c.read("44 BC"), Some(Date(4957, 1, 1)));
        assert_eq!(c.read("1066 AD"), Some(Date(6066, 1, 1)));
        assert_eq!(c.all(5001)[2].1, "754 AUC");
        assert_eq!(c.all(4248)[2].1, "1 AUC");
    }
    #[test]
    fn shifting() {
        let s = "1066.9.15 = { } # 1066.1.1\nx = \"867.1.1\" y = 867.1.1 v = 1.2.3.4 -221.1.1 = {}\r\n";
        let (t, n) = shift_script(s, 5000, -4000, 2000);
        assert_eq!(t, "6066.9.15 = { } # 1066.1.1\nx = \"867.1.1\" y = 5867.1.1 v = 1.2.3.4 4780.1.1 = {}\r\n");
        assert_eq!(n, 3);
        assert_eq!(shift_script(&t, 5000, -4000, 2000).1, 0);
    }
}

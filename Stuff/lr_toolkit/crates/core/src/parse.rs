//! Paradox script parser. Borrows from the text, so a file is read once and nothing is copied until it is kept.
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Val<'a> {
    Str(&'a str),
    Block(Vec<Node<'a>>),
}

/// `key = value`, `key = { ... }`, or a bare value (key is None). `tag` is the word before a block: rgb, hsv, RANGE, LIST.
#[derive(Debug)]
pub struct Node<'a> {
    pub key: Option<&'a str>,
    pub tag: Option<&'a str>,
    pub val: Val<'a>,
    pub line: u32,
    /// Where the whole thing stands in the text, and where its value does (braces and quotes included).
    pub at: (usize, usize),
    pub val_at: (usize, usize),
}

impl<'a> Node<'a> {
    pub fn str(&self) -> Option<&'a str> {
        if let Val::Str(s) = self.val { Some(s) } else { None }
    }
    pub fn block(&self) -> Option<&[Node<'a>]> {
        if let Val::Block(b) = &self.val { Some(b) } else { None }
    }
}

/// First plain value of `key` in a block.
pub fn get<'a>(b: &[Node<'a>], key: &str) -> Option<&'a str> {
    b.iter().find(|n| n.key == Some(key)).and_then(|n| n.str())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum T<'a> {
    Word(&'a str),
    Op,
    Open,
    Close,
    End,
}

struct Lexer<'a> {
    s: &'a str,
    i: usize,
    line: u32,
    /// Length of a byte order mark before the text.
    base: usize,
    /// End of the last token handed out.
    done: usize,
}

/// Token, line, start and end.
type Tok<'a> = (T<'a>, u32, usize, usize);

impl<'a> Lexer<'a> {
    fn next(&mut self) -> Tok<'a> {
        let (t, line, a) = self.scan();
        (t, line, a + self.base, self.i + self.base)
    }
    fn scan(&mut self) -> (T<'a>, u32, usize) {
        let b = self.s.as_bytes();
        loop {
            let Some(&c) = b.get(self.i) else { return (T::End, self.line, self.i) };
            match c {
                b'\n' => {
                    self.line += 1;
                    self.i += 1;
                }
                b' ' | b'\t' | b'\r' | b';' => self.i += 1,
                b'#' => {
                    while self.i < b.len() && b[self.i] != b'\n' {
                        self.i += 1;
                    }
                }
                _ => break,
            }
        }
        let (start, line) = (self.i, self.line);
        match b[start] {
            b'{' => {
                self.i += 1;
                (T::Open, line, start)
            }
            b'}' => {
                self.i += 1;
                (T::Close, line, start)
            }
            b'=' | b'<' | b'>' => {
                self.i += 1;
                if b.get(self.i) == Some(&b'=') {
                    self.i += 1;
                }
                (T::Op, line, start)
            }
            b'!' | b'?' if b.get(start + 1) == Some(&b'=') => {
                self.i += 2;
                (T::Op, line, start)
            }
            b'"' => {
                self.i += 1;
                while self.i < b.len() && b[self.i] != b'"' {
                    if b[self.i] == b'\n' {
                        self.line += 1;
                    }
                    self.i += if b[self.i] == b'\\' { 2 } else { 1 };
                }
                let end = self.i.min(b.len());
                self.i = (end + 1).min(b.len());
                (T::Word(self.s.get(start + 1..end).unwrap_or("")), line, start)
            }
            _ => {
                self.i += 1;
                while self.i < b.len() {
                    match b[self.i] {
                        b' ' | b'\t' | b'\r' | b'\n' | b'{' | b'}' | b'=' | b'<' | b'>' | b'#' | b'"' | b';' => break,
                        b'!' | b'?' if b.get(self.i + 1) == Some(&b'=') => break,
                        _ => self.i += 1,
                    }
                }
                (T::Word(&self.s[start..self.i]), line, start)
            }
        }
    }
}

/// Tolerant, as the game is. Brace problems are returned beside the nodes as (line, message).
pub fn parse(s: &str) -> (Vec<Node<'_>>, Vec<(u32, String)>) {
    let base = if s.starts_with('\u{feff}') { 3 } else { 0 };
    let mut lx = Lexer { s: &s[base..], i: 0, line: 1, base, done: 0 };
    let mut peek = lx.next();
    let mut errs = Vec::new();
    let mut out = Vec::new();
    loop {
        block(&mut lx, &mut peek, &mut out, &mut errs, None);
        if peek.0 == T::End {
            break;
        }
        errs.push((peek.1, "closing brace without an opening one".into()));
        peek = lx.next();
    }
    (out, errs)
}

fn block<'a>(lx: &mut Lexer<'a>, peek: &mut Tok<'a>, out: &mut Vec<Node<'a>>, errs: &mut Vec<(u32, String)>, open: Option<(u32, &str)>) {
    macro_rules! adv {
        () => {{
            let t = *peek;
            lx.done = t.3;
            *peek = lx.next();
            t
        }};
    }
    macro_rules! inner {
        ($line:expr, $name:expr) => {{
            let mut v = Vec::new();
            block(lx, peek, &mut v, errs, Some(($line, $name)));
            if peek.0 == T::Close {
                adv!();
            }
            Val::Block(v)
        }};
    }
    loop {
        match peek.0 {
            T::Close => return,
            T::End => {
                if let Some((l, k)) = open {
                    errs.push((l, format!("block '{k}' is never closed")));
                }
                return;
            }
            T::Op => {
                adv!();
            }
            T::Open => {
                let (_, line, a, _) = adv!();
                let val = inner!(line, "{");
                out.push(Node { key: None, tag: None, val, line, at: (a, lx.done), val_at: (a, lx.done) });
            }
            T::Word(w) => {
                let (_, line, a, b) = adv!();
                if peek.0 != T::Op {
                    out.push(Node { key: None, tag: None, val: Val::Str(w), line, at: (a, b), val_at: (a, b) });
                    continue;
                }
                adv!();
                let va = peek.2;
                match peek.0 {
                    T::Open => {
                        adv!();
                        let val = inner!(line, w);
                        out.push(Node { key: Some(w), tag: None, val, line, at: (a, lx.done), val_at: (va, lx.done) });
                    }
                    T::Word(v) => {
                        adv!();
                        if peek.0 == T::Open && matches!(v, "rgb" | "hsv" | "hsv360" | "RANGE" | "LIST" | "range" | "list") {
                            adv!();
                            let val = inner!(line, w);
                            out.push(Node { key: Some(w), tag: Some(v), val, line, at: (a, lx.done), val_at: (va, lx.done) });
                        } else {
                            out.push(Node { key: Some(w), tag: None, val: Val::Str(v), line, at: (a, lx.done), val_at: (va, lx.done) });
                        }
                    }
                    _ => errs.push((line, format!("'{w} =' has no value"))),
                }
            }
        }
    }
}

/// Texts that stand in for files of the mod, by relative path: how a change is tried before it is written.
pub type Overlay = crate::Map<String, String>;

/// A program started without a console window flashing up.
pub fn quiet(program: &str) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

pub fn read(p: &Path) -> String {
    match std::fs::read(p) {
        Ok(b) => String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()),
        Err(_) => String::new(),
    }
}

/// Files with an extension under `root/sub`, as (path relative to root with /, full path), sorted by relative path.
pub fn files(root: &Path, sub: &str, ext: &str) -> Vec<(String, PathBuf)> {
    let mut v: Vec<_> = walkdir::WalkDir::new(root.join(sub))
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)))
        .filter_map(|e| Some((e.path().strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/"), e.into_path())))
        .collect();
    v.sort();
    v
}

/// Index where a line's comment starts (a # outside quotes), else its length.
pub fn code_end(line: &str) -> usize {
    let mut q = false;
    for (i, c) in line.bytes().enumerate() {
        match c {
            b'"' => q = !q,
            b'#' if !q => return i,
            _ => {}
        }
    }
    line.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basics() {
        let (n, e) = parse("\u{feff}a = { b = \"x # y\" # note\n c ?= 3 d >= 4 { e } color = rgb { 1 2 3 } f }\n6066.1.1 = { holder = x }");
        assert!(e.is_empty(), "{e:?}");
        assert_eq!(n.len(), 2);
        let a = n[0].block().unwrap();
        assert_eq!(get(a, "b"), Some("x # y"));
        assert_eq!(get(a, "c"), Some("3"));
        assert_eq!(a[4].tag, Some("rgb"));
        assert_eq!(a[5].str(), Some("f"));
        assert_eq!(n[1].line, 3);
    }
    #[test]
    fn places() {
        let s = "\u{feff}# ä\na = { b = \"x\" # c }\n d = { e } } # z\nf = 1";
        let (n, _) = parse(s);
        let at = |r: (usize, usize)| &s[r.0..r.1];
        assert_eq!(at(n[0].at), "a = { b = \"x\" # c }\n d = { e } }");
        let a = n[0].block().unwrap();
        assert_eq!((at(a[0].val_at), at(a[1].val_at), at(a[1].at)), ("\"x\"", "{ e }", "d = { e }"));
        assert_eq!(at(n[1].at), "f = 1");
    }
    #[test]
    fn braces() {
        assert_eq!(parse("a = { b = 1").1.len(), 1);
        let (n, e) = parse("a = 1 } b = 2");
        assert_eq!((n.len(), e.len()), (2, 1));
    }
}

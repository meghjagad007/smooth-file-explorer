//! Text and code to be read next to the files. The colours go by what is alike in most languages, and are only a help.
use smooth_compose::painter::Shared;
use smooth_compose::{Rich, Run};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    Plain,
    Word,
    Key,
    Text,
    Number,
    Remark,
}
use Shade::*;

/// How a language writes what is not code.
struct Way {
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    /// `name: value` or `name = value`.
    keys: bool,
    words: bool,
}

fn way(ext: &str) -> Option<Way> {
    let c = Some(("/*", "*/"));
    Some(match ext {
        "json" | "jsonc" | "json5" | "uproject" => Way { line: &["//"], block: c, keys: true, words: true },
        "toml" | "yaml" | "yml" | "env" | "lock" | "conf" | "cfg" | "gitignore" => Way { line: &["#"], block: None, keys: true, words: true },
        "ini" => Way { line: &[";", "#"], block: None, keys: true, words: false },
        "html" | "htm" | "xml" | "vue" | "svelte" => Way { line: &[], block: Some(("<!--", "-->")), keys: false, words: false },
        "css" | "scss" | "less" => Way { line: &[], block: c, keys: true, words: false },
        "py" | "rb" | "sh" | "bash" | "zsh" | "fish" | "r" | "jl" | "pl" | "gd" => Way { line: &["#"], block: None, keys: false, words: true },
        "ps1" | "psm1" => Way { line: &["#"], block: Some(("<#", "#>")), keys: false, words: true },
        "sql" | "lua" => Way { line: &["--"], block: None, keys: false, words: true },
        "bat" | "cmd" => Way { line: &["::", "REM ", "rem "], block: None, keys: false, words: true },
        "tex" => Way { line: &["%"], block: None, keys: false, words: false },
        "" | "txt" | "log" | "csv" | "tsv" | "rst" | "srt" | "vtt" | "diff" | "patch" => return None,
        _ => Way { line: &["//"], block: c, keys: false, words: true },
    })
}

const WORDS: &str = " abstract and as assert async await begin bool boolean break case catch char class const continue crate def default defer del delete do double elif else elseif end enum except export extends extern false final finally float fn for foreach from func function global go goto if impl implements import in inline int interface is lambda let local long loop match mod module move mut namespace new nil none not null operator or override package param pass private protected pub public raise readonly ref repeat return select self short signed sizeof static string struct super switch template then this throw trait true try type typedef typeof undefined union unsafe unsigned until use using val var virtual void volatile where while with yield ";

/// The shades of a line, as numbers of letters. `inside`: a remark over several lines goes on.
fn shades(s: &str, ext: &str, way: &Way, inside: &mut bool) -> Vec<(usize, Shade)> {
    let c: Vec<char> = s.chars().collect();
    let at = |i: usize, p: &str| p.chars().enumerate().all(|(n, x)| c.get(i + n) == Some(&x));
    let mut out: Vec<(usize, Shade)> = vec![];
    let mut put = |n: usize, k: Shade| match out.last_mut() {
        Some(l) if l.1 == k => l.0 += n,
        _ if n > 0 => out.push((n, k)),
        _ => {}
    };
    let word = |x: char| x.is_alphanumeric() || x == '_';
    let (mut i, mut first) = (0, true);
    while i < c.len() {
        if *inside {
            let (_, end) = way.block.unwrap_or(("", ""));
            let to = (i..c.len()).find(|n| at(*n, end));
            let n = to.map_or(c.len(), |t| t + end.chars().count());
            put(n - i, Remark);
            *inside = to.is_none();
            i = n;
            continue;
        }
        if way.block.is_some_and(|b| at(i, b.0)) {
            let n = way.block.map_or(1, |b| b.0.chars().count());
            put(n, Remark);
            *inside = true;
            i += n;
            continue;
        }
        // A sign in the middle of something, as in an address, begins no remark.
        let free = i == 0 || c[i - 1].is_whitespace() || matches!(c[i - 1], ';' | '{' | '}' | ')' | ',');
        if free && way.line.iter().any(|l| at(i, l)) {
            put(c.len() - i, Remark);
            break;
        }
        let x = c[i];
        // What `name: value` or `name = value` begins with.
        let names = |n: usize| {
            let next = (n..c.len()).find(|n| !c[*n].is_whitespace());
            way.keys && next.is_some_and(|n| c[n] == ':' || c[n] == '=')
        };
        if matches!(x, '"' | '\'' | '`') {
            let mut n = i + 1;
            while n < c.len() && c[n] != x {
                n += if c[n] == '\\' { 2 } else { 1 };
            }
            let closed = n < c.len();
            // An apostrophe is one letter in some languages, and none at all in others.
            if x == '\'' && (!closed || ext == "rs" && n - i > 4 || i > 0 && word(c[i - 1])) {
                put(1, Plain);
                i += 1;
                continue;
            }
            let n = (n + 1).min(c.len());
            put(n - i, if names(n) { Key } else { Text });
            (i, first) = (n, false);
            continue;
        }
        if x.is_ascii_digit() {
            let n = (i..c.len()).find(|n| !word(c[*n]) && c[*n] != '.').unwrap_or(c.len());
            put(n - i, Number);
            (i, first) = (n, false);
            continue;
        }
        if word(x) {
            let n = (i..c.len()).find(|n| !word(c[*n]) && !(way.keys && matches!(c[*n], '-' | '.'))).unwrap_or(c.len());
            let w: String = c[i..n].iter().collect();
            let k = if first && names(n) {
                Key
            } else if way.words && WORDS.contains(&format!(" {} ", if ext == "sql" { w.to_lowercase() } else { w })) {
                Word
            } else {
                Plain
            };
            put(n - i, k);
            (i, first) = (n, false);
            continue;
        }
        first &= x.is_whitespace() || x == '-' || x == '{';
        put(1, Plain);
        i += 1;
    }
    out
}

pub struct Line {
    pub text: Rich,
    pub shades: Vec<Shade>,
    pub y: f32,
}
pub struct Code {
    text: String,
    ext: String,
    w: f32,
    pub lines: Vec<Line>,
    pub high: f32,
    /// Not all of it is here.
    pub cut: bool,
}
impl Code {
    pub fn new(text: String, ext: String, cut: bool) -> Code {
        Code { text, ext, w: 0.0, lines: vec![], high: 0.0, cut }
    }
    pub fn lay(&mut self, sh: &Shared, w: f32) {
        const MOST: usize = 260;
        const HIGH: f32 = 4800.0;
        const LONG: usize = 600;
        const SIZE: f32 = 12.5;
        if self.w == w {
            return;
        }
        self.w = w;
        self.lines.clear();
        let way = way(&self.ext);
        let (mut inside, mut y) = (false, 0.0);
        for (n, s) in self.text.lines().enumerate() {
            if n == MOST || y > HIGH {
                self.cut = true;
                break;
            }
            let s: String = s.replace('\t', "    ").chars().take(LONG).collect();
            let v = match &way {
                Some(w) => shades(&s, &self.ext, w, &mut inside),
                None => vec![(s.chars().count(), Plain)],
            };
            let run = |n: usize| Run { letters: n, size: SIZE, weight: 350, italic: false, mono: true, strike: false, under: false };
            let mut runs: Vec<Run> = v.iter().map(|x| run(x.0)).collect();
            if runs.is_empty() {
                runs.push(run(0));
            }
            let Ok(text) = sh.rich(&s, &runs, w, 18.0) else { continue };
            let h = text.h;
            self.lines.push(Line { text, shades: v.into_iter().map(|x| x.1).collect(), y });
            y += h;
        }
        self.high = y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn see(s: &str, ext: &str) -> Vec<(String, Shade)> {
        let mut inside = false;
        s.lines()
            .flat_map(|l| {
                let c: Vec<char> = l.chars().collect();
                let mut n = 0;
                let v = shades(l, ext, &way(ext).unwrap(), &mut inside);
                assert_eq!(v.iter().map(|x| x.0).sum::<usize>(), c.len(), "{l}");
                v.into_iter()
                    .map(|(k, x)| {
                        n += k;
                        (c[n - k..n].iter().collect::<String>(), x)
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|x| x.1 != Plain)
            .collect()
    }
    fn is(v: &[(&str, Shade)]) -> Vec<(String, Shade)> {
        v.iter().map(|x| (x.0.to_string(), x.1)).collect()
    }
    #[test]
    fn code_has_shades() {
        assert_eq!(see("let a = 'x'; // \"no\"", "rs"), is(&[("let", Word), ("'x'", Text), ("// \"no\"", Remark)]));
        assert_eq!(see("fn f<'a>(s: &'a str)", "rs"), is(&[("fn", Word)]));
        assert_eq!(see("a /* b\nc */ 12", "c"), is(&[("/* b", Remark), ("c */", Remark), ("12", Number)]));
        assert_eq!(see("{\"a\": \"b\", \"c\": true}", "json"), is(&[("\"a\"", Key), ("\"b\"", Text), ("\"c\"", Key), ("true", Word)]));
        assert_eq!(see("url: http://x.y # z", "yaml"), is(&[("url", Key), ("# z", Remark)]));
        assert_eq!(see("s = \"a\\\"b\" # c", "py"), is(&[("\"a\\\"b\"", Text), ("# c", Remark)]));
        assert_eq!(see("SELECT x -- all", "sql"), is(&[("SELECT", Word), ("-- all", Remark)]));
        // Nothing half finished breaks it.
        for s in ["\"abc\\", "'", "`", "/*", "ż\"ó", "0x"] {
            see(s, "js");
        }
    }
}

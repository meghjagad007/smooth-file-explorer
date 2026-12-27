//! Markdown, one line at a time: what each letter looks like, and which letters only say how others do.
//! Nothing is ever changed or lost by reading it this way; what is not understood is plain text.

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const STRIKE: u8 = 4;
pub const CODE: u8 = 8;
pub const MARK: u8 = 16;
/// Only says how other letters look.
pub const SIGN: u8 = 32;
pub const TAG: u8 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    pub bits: u8,
    /// Position in `Line::links`, from 1.
    pub link: u16,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    /// `[[Name#Heading|shown]]`: the name only.
    Note(String),
    Web(String),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    Text,
    Head(u8),
    Quote,
    Bullet,
    Number,
    Task(bool),
    Rule,
    /// The line that begins or ends code.
    Fence,
    Code,
    Table,
    Picture,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub kind: Kind,
    /// How deep a list item is.
    pub depth: usize,
    /// Letters at the start that are drawn as something else: a dot, a box, a bar.
    pub lead: usize,
    /// One for every letter.
    pub looks: Vec<Look>,
    pub links: Vec<Link>,
}
impl Line {
    pub fn listed(&self) -> bool {
        matches!(self.kind, Kind::Bullet | Kind::Number | Kind::Task(_))
    }
}

/// What the lines before have opened: the sign that ends it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Open(Option<String>);

/// Read a line. `first`: it is the first of the file, where `---` opens a list of facts.
pub fn line(s: &str, open: &mut Open, first: bool) -> Line {
    let c: Vec<char> = s.trim_end_matches('\r').chars().collect();
    let mut l = Line { looks: vec![Look::default(); s.chars().count()], ..Default::default() };
    let t = s.trim();
    let whole = |l: &mut Line, kind, bits| {
        l.kind = kind;
        l.looks.iter_mut().for_each(|k| k.bits = bits);
    };
    if let Some(end) = &open.0 {
        let sign = end.chars().next().unwrap_or('`');
        if t.starts_with(end.as_str()) && t.chars().all(|x| x == sign) {
            open.0 = None;
            whole(&mut l, Kind::Fence, SIGN | CODE);
        } else {
            whole(&mut l, Kind::Code, CODE);
        }
        return l;
    }
    if first && t == "---" {
        open.0 = Some("---".into());
        whole(&mut l, Kind::Fence, SIGN | CODE);
        return l;
    }
    for sign in ['`', '~'] {
        let n = t.chars().take_while(|x| *x == sign).count();
        if n >= 3 && !t[n..].contains('`') {
            open.0 = Some(sign.to_string().repeat(n));
            whole(&mut l, Kind::Fence, SIGN | CODE);
            return l;
        }
    }
    let bare: String = t.chars().filter(|x| !x.is_whitespace()).collect();
    if bare.len() >= 3 && ["-", "*", "_"].iter().any(|x| bare.replace(x, "").is_empty()) {
        whole(&mut l, Kind::Rule, SIGN);
        return l;
    }
    let pad = c.iter().take_while(|x| x.is_whitespace()).count();
    let wide: usize = c[..pad].iter().map(|x| if *x == '\t' { 4 } else { 1 }).sum();
    let rest = &c[pad..];
    let space = |i: usize| rest.get(i).is_some_and(|x| *x == ' ');
    let hashes = rest.iter().take_while(|x| **x == '#').count();
    let digits = rest.iter().take_while(|x| x.is_ascii_digit()).count();
    if (1..=6).contains(&hashes) && space(hashes) {
        l.kind = Kind::Head(hashes as u8);
        l.looks[..pad + hashes + 1].iter_mut().for_each(|k| k.bits = SIGN);
        letters(&c, pad + hashes + 1, c.len(), Look::default(), &mut l);
        return l;
    }
    if rest.first() == Some(&'>') {
        l.kind = Kind::Quote;
        l.lead = pad + 1 + space(1) as usize;
    } else if matches!(rest.first(), Some('-' | '*' | '+')) && space(1) {
        l.kind = Kind::Bullet;
        l.lead = pad + 2;
        let task = rest.get(2) == Some(&'[') && matches!(rest.get(3), Some(' ' | 'x' | 'X')) && rest.get(4) == Some(&']') && (space(5) || rest.len() == 5);
        if task {
            l.kind = Kind::Task(rest[3] != ' ');
            l.lead = (pad + 6).min(c.len());
        }
        l.depth = wide / 2;
    } else if (1..=9).contains(&digits) && matches!(rest.get(digits), Some('.' | ')')) && space(digits + 1) {
        l.kind = Kind::Number;
        l.lead = pad + digits + 2;
        l.depth = wide / 2;
    } else if rest.first() == Some(&'|') && rest.iter().filter(|x| **x == '|').count() > 1 {
        l.kind = Kind::Table;
    } else if t.starts_with("![") && (t.ends_with(')') || t.ends_with("]]")) {
        l.kind = Kind::Picture;
    }
    let from = l.lead;
    l.looks[..from].iter_mut().for_each(|k| k.bits = SIGN);
    letters(&c, from, c.len(), Look::default(), &mut l);
    if l.kind == Kind::Picture && l.links.len() != 1 {
        l.kind = Kind::Text;
    }
    l
}

fn find(c: &[char], from: usize, to: usize, what: &str) -> Option<usize> {
    let w: Vec<char> = what.chars().collect();
    (from..(to + 1).saturating_sub(w.len())).find(|&i| c[i..].starts_with(&w))
}
/// The looks of the letters between two places, on top of what they have from around.
fn letters(c: &[char], lo: usize, hi: usize, base: Look, out: &mut Line) {
    // Nobody writes such a line by hand, and looking for pairs in it takes long.
    if hi - lo > 8000 {
        return;
    }
    out.looks[lo..hi].fill(base);
    let sign = Look { bits: base.bits | SIGN, ..base };
    let mut i = lo;
    'next: while i < hi {
        let at = |s: &str| c[i..hi].starts_with(&s.chars().collect::<Vec<_>>());
        let before = (i > lo).then(|| c[i - 1]);
        if c[i] == '\\' && i + 1 < hi && c[i + 1].is_ascii_punctuation() {
            out.looks[i] = sign;
            i += 2;
            continue;
        }
        if c[i] == '`' {
            let n = c[i..hi].iter().take_while(|x| **x == '`').count();
            let ticks = "`".repeat(n);
            if let Some(e) = find(c, i + n, hi, &ticks) {
                out.looks[i..e + n].fill(sign);
                out.looks[i + n..e].fill(Look { bits: base.bits | CODE, ..base });
                i = e + n;
                continue;
            }
            i += n;
            continue;
        }
        let picture = at("![") as usize;
        if c[i + picture..hi].starts_with(&['[', '[']) {
            let from = i + picture + 2;
            if let Some(e) = find(c, from, hi, "]]").filter(|e| *e > from) {
                let bar = c[from..e].iter().position(|x| *x == '|').map(|p| from + p);
                let name: String = c[from..bar.unwrap_or(e)].iter().collect();
                out.links.push(Link::Note(name.split('#').next().unwrap_or_default().trim().to_string()));
                let link = out.links.len() as u16;
                out.looks[i..e + 2].fill(Look { link, ..sign });
                out.looks[bar.map_or(from, |b| b + 1)..e].fill(Look { link, ..base });
                i = e + 2;
                continue;
            }
        }
        if c.get(i + picture) == Some(&'[') && i + picture < hi {
            let from = i + picture + 1;
            // Brackets inside belong to the text.
            let mut deep = 0;
            let close = (from..hi).find(|&j| {
                match c[j] {
                    '[' => deep += 1,
                    ']' if deep == 0 => return true,
                    ']' => deep -= 1,
                    _ => {}
                }
                false
            });
            let ends = close.filter(|e| e + 1 < hi && c[e + 1] == '(').and_then(|e| Some((e, find(c, e + 2, hi, ")")?)));
            if let Some((e, end)) = ends {
                let to: String = c[e + 2..end].iter().collect();
                let to = to.trim().trim_start_matches('<');
                // A title may follow the address.
                let to = to.split(" \"").next().unwrap_or_default().trim_end_matches('>').trim();
                out.links.push(Link::Web(to.to_string()));
                let look = Look { link: out.links.len() as u16, ..base };
                letters(c, from, e, look, out);
                out.looks[i..from].fill(Look { bits: base.bits | SIGN, ..look });
                out.looks[e..=end].fill(Look { bits: base.bits | SIGN, ..look });
                i = end + 1;
                continue;
            }
        }
        for (s, bit) in [("**", BOLD), ("__", BOLD), ("~~", STRIKE), ("==", MARK), ("*", ITALIC), ("_", ITALIC)] {
            let n = s.len();
            if !at(s) {
                continue;
            }
            let letter = |x: Option<&char>| x.is_some_and(|x| x.is_alphanumeric());
            // Names with underscores are names.
            let word = s.starts_with('_');
            if c.get(i + n).is_none_or(|x| x.is_whitespace()) || i + n >= hi || word && letter(before.as_ref()) {
                continue;
            }
            let mut from = i + n;
            while let Some(mut e) = find(c, from + 1, hi, s) {
                // Of three, the last two.
                while n == 2 && e + n < hi && c[e + n] == c[i] {
                    e += 1;
                }
                let ends = !c[e - 1].is_whitespace() && !(word && letter(c.get(e + n)));
                // One star does not end at two.
                let double = n == 1 && (e + 1 < hi && c[e + 1] == c[i] || c[e - 1] == c[i]);
                if ends && !double {
                    letters(c, i + n, e, Look { bits: base.bits | bit, ..base }, out);
                    out.looks[i..i + n].fill(sign);
                    out.looks[e..e + n].fill(sign);
                    i = e + n;
                    continue 'next;
                }
                from = if double { e + 1 } else { e };
            }
            break;
        }
        if base.link == 0 && (at("https://") || at("http://")) && !before.is_some_and(|x| x.is_alphanumeric()) {
            let mut e = i + c[i..hi].iter().take_while(|x| !x.is_whitespace() && !matches!(x, '<' | '>' | '"')).count();
            while matches!(c[e - 1], '.' | ',' | ';' | ':' | '!' | '?' | ')' | '\'') {
                e -= 1;
            }
            out.links.push(Link::Web(c[i..e].iter().collect()));
            out.looks[i..e].fill(Look { link: out.links.len() as u16, ..base });
            i = e;
            continue;
        }
        if c[i] == '#' && before.is_none_or(|x| x.is_whitespace()) {
            let n = c[i + 1..hi].iter().take_while(|x| x.is_alphanumeric() || matches!(x, '-' | '_' | '/')).count();
            if n > 0 && c[i + 1..=i + n].iter().any(|x| !x.is_ascii_digit()) {
                out.looks[i..=i + n].fill(Look { bits: base.bits | TAG, ..base });
                i += n + 1;
                continue;
            }
        }
        i += 1;
    }
}

/// The text without the signs, as one reads it.
pub fn plain(s: &str, l: &Line) -> String {
    s.chars().zip(&l.looks).filter(|(_, k)| k.bits & SIGN == 0).map(|p| p.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn one(s: &str) -> Line {
        let l = line(s, &mut Open::default(), false);
        assert_eq!(l.looks.len(), s.chars().count(), "{s}");
        l
    }
    fn read(s: &str) -> String {
        plain(s, &one(s))
    }
    fn with(s: &str, bit: u8) -> String {
        s.chars().zip(&one(s).looks).filter(|(_, k)| k.bits & bit != 0 && k.bits & SIGN == 0).map(|p| p.0).collect()
    }
    #[test]
    fn kinds_of_lines() {
        for (s, k, text) in [
            ("# One", Kind::Head(1), "One"),
            ("### Żółw #tag", Kind::Head(3), "Żółw #tag"),
            ("#tag", Kind::Text, "#tag"),
            ("- a", Kind::Bullet, "a"),
            ("  - [ ] do", Kind::Task(false), "do"),
            ("- [x] done", Kind::Task(true), "done"),
            ("- [ ]", Kind::Task(false), ""),
            ("12. twelve", Kind::Number, "twelve"),
            ("1.5 is a number", Kind::Text, "1.5 is a number"),
            ("> said", Kind::Quote, "said"),
            ("---", Kind::Rule, ""),
            ("* * *", Kind::Rule, ""),
            ("| a | b |", Kind::Table, "| a | b |"),
            ("![[x.png]]", Kind::Picture, "x.png"),
            ("", Kind::Text, ""),
        ] {
            assert_eq!((one(s).kind, read(s).as_str()), (k, text), "{s}");
        }
        assert_eq!(one("    - deep").depth, 2);
    }
    #[test]
    fn letters_in_a_line() {
        let s = "a **bold *both*** `co*de*` ~~no~~ ==hi== snake_case_name 2 * 3 * 4";
        assert_eq!(read(s), "a bold both co*de* no hi snake_case_name 2 * 3 * 4");
        assert_eq!((with(s, BOLD).as_str(), with(s, ITALIC).as_str(), with(s, CODE).as_str()), ("bold both", "both", "co*de*"));
        assert_eq!((with(s, STRIKE).as_str(), with(s, MARK).as_str()), ("no", "hi"));
        assert_eq!(read(r"\*not\* **open"), "*not* **open");
        assert_eq!(with("see #work/now and #12, a#b", TAG), "#work/now");
    }
    #[test]
    fn links() {
        let s = "[[Plan#Goals|the plan]] and [a *b*](https://x.y/z \"T\") https://q.r/s. [no] [[]]";
        let l = one(s);
        assert_eq!(l.links, [Link::Note("Plan".into()), Link::Web("https://x.y/z".into()), Link::Web("https://q.r/s".into())]);
        assert_eq!(read(s), "the plan and a b https://q.r/s. [no] [[]]");
    }
    #[test]
    fn code_goes_on_until_it_ends() {
        let mut o = Open::default();
        let kinds: Vec<Kind> = ["---", "tags: a", "---", "```rust", "# not", "``", "```", "# yes"].iter().enumerate().map(|(i, s)| line(s, &mut o, i == 0).kind).collect();
        assert_eq!(kinds, [Kind::Fence, Kind::Code, Kind::Fence, Kind::Fence, Kind::Code, Kind::Code, Kind::Fence, Kind::Head(1)]);
    }
    #[test]
    fn nothing_breaks_it() {
        // Every combination of a few signs is read without falling over.
        let signs = ["*", "_", "[", "]", "(", ")", "`", "!", "#", " ", "a", "\\", "~", "=", "|", "ż"];
        let mut n = 1u64;
        for _ in 0..20_000 {
            let mut s = String::new();
            for _ in 0..14 {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s += signs[(n >> 33) as usize % signs.len()];
            }
            one(&s);
        }
        one(&"*".repeat(5000));
    }
}

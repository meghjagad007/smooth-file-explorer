//! A text file being changed: lines, the caret, going back and forth between changes, and getting it to the disk
//! without ever leaving half of it there.
use crate::md;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    /// In letters.
    pub col: usize,
}
pub fn pos(line: usize, col: usize) -> Pos {
    Pos { line, col }
}

#[derive(Clone, Debug)]
struct Change {
    at: Pos,
    out: String,
    put: String,
    before: (Pos, Pos),
    /// More may be added to it while somebody goes on typing.
    typing: bool,
}

/// What a file was like when we last saw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    time: Option<SystemTime>,
    size: u64,
}
pub fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    Some(Stamp { time: m.modified().ok(), size: m.len() })
}

#[derive(Clone, Debug, Default)]
pub struct Note {
    pub lines: Vec<String>,
    pub caret: Pos,
    pub anchor: Pos,
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// Counts changes.
    pub rev: u64,
    pub saved: u64,
    crlf: bool,
    bom: bool,
    pub stamp: Option<Stamp>,
}

/// Larger ones are no notes.
pub const MOST: u64 = 512 << 10;

pub fn is_note(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

fn len(s: &str) -> usize {
    s.chars().count()
}
fn byte(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |c| c.0)
}
/// Where a text ends that begins at a place.
fn end(at: Pos, s: &str) -> Pos {
    let n = s.matches('\n').count();
    let last = len(s.rsplit('\n').next().unwrap_or_default());
    if n == 0 {
        pos(at.line, at.col + last)
    } else {
        pos(at.line + n, last)
    }
}

impl Note {
    pub fn new(text: &str) -> Note {
        let (bom, text) = (text.starts_with('\u{feff}'), text.trim_start_matches('\u{feff}'));
        let (all, with) = (text.matches('\n').count(), text.matches("\r\n").count());
        // A file with both kinds of endings keeps them where they are.
        let crlf = all > 0 && all == with;
        let text = if crlf { text.replace("\r\n", "\n") } else { text.to_string() };
        Note { lines: text.split('\n').map(String::from).collect(), crlf, bom, ..Default::default() }
    }
    /// `None` if this is no text we could give back unchanged.
    pub fn read(p: &Path) -> Result<Note, String> {
        let s = stamp(p);
        match std::fs::read(p) {
            Ok(b) if b.len() as u64 > MOST => Err("This file is too long for a note.".into()),
            Ok(b) => String::from_utf8(b).map(|t| Note { stamp: s, ..Note::new(&t) }).map_err(|_| "This file is not UTF-8 text.".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err("This note is not there any more.".into()),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn text(&self) -> String {
        let t = self.lines.join(if self.crlf { "\r\n" } else { "\n" });
        if self.bom {
            format!("\u{feff}{t}")
        } else {
            t
        }
    }
    pub fn changed(&self) -> bool {
        self.rev != self.saved
    }
    /// Write it. If somebody else changed the file meanwhile, theirs stays, and ours goes next to it: its path comes back.
    pub fn save(&mut self, p: &Path) -> Result<Option<PathBuf>, String> {
        let now = stamp(p);
        let theirs = now.is_some() && now != self.stamp;
        let to = if theirs { beside(p) } else { p.to_path_buf() };
        put(&to, self.text().as_bytes()).map_err(|e| e.to_string())?;
        self.saved = self.rev;
        if theirs {
            return Ok(Some(to));
        }
        self.stamp = stamp(p);
        Ok(None)
    }

    pub fn len(&self, line: usize) -> usize {
        len(&self.lines[line])
    }
    pub fn last(&self) -> Pos {
        let n = self.lines.len() - 1;
        pos(n, self.len(n))
    }
    pub fn clamp(&self, p: Pos) -> Pos {
        let line = p.line.min(self.lines.len() - 1);
        pos(line, p.col.min(self.len(line)))
    }
    pub fn selection(&self) -> (Pos, Pos) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    pub fn between(&self, a: Pos, b: Pos) -> String {
        let cut = |l: usize, from: usize, to: usize| {
            let s = &self.lines[l];
            &s[byte(s, from)..byte(s, to)]
        };
        if a.line == b.line {
            return cut(a.line, a.col, b.col).to_string();
        }
        let mut out = cut(a.line, a.col, usize::MAX).to_string();
        for l in &self.lines[a.line + 1..b.line] {
            out += "\n";
            out += l;
        }
        out + "\n" + cut(b.line, 0, b.col)
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.selection();
        self.between(a, b)
    }
    pub fn place(&mut self, p: Pos, select: bool) {
        self.caret = self.clamp(p);
        if !select {
            self.anchor = self.caret;
        }
        self.pause();
    }
    /// What is typed next can be taken back by itself.
    pub fn pause(&mut self) {
        if let Some(c) = self.undo.last_mut() {
            c.typing = false;
        }
    }

    fn swap(&mut self, a: Pos, b: Pos, with: &str) {
        let head = self.lines[a.line][..byte(&self.lines[a.line], a.col)].to_string();
        let tail = self.lines[b.line][byte(&self.lines[b.line], b.col)..].to_string();
        let new: Vec<String> = (head + with + &tail).split('\n').map(String::from).collect();
        self.lines.splice(a.line..=b.line, new);
        self.rev += 1;
    }
    /// Every change goes through here.
    fn change(&mut self, a: Pos, b: Pos, with: &str, typing: bool) {
        let out = self.between(a, b);
        if out == with {
            return;
        }
        let before = (self.caret, self.anchor);
        self.swap(a, b, with);
        self.caret = end(a, with);
        self.anchor = self.caret;
        self.redo.clear();
        if let Some(c) = self.undo.last_mut().filter(|c| typing && c.typing && out.is_empty() && end(c.at, &c.put) == a) {
            c.put += with;
            // A word at a time.
            c.typing = !with.contains(char::is_whitespace);
            return;
        }
        self.undo.push(Change { at: a, out, put: with.into(), before, typing });
        const DEEP: usize = 2000;
        if self.undo.len() > DEEP {
            self.undo.remove(0);
        }
    }
    pub fn undo(&mut self) -> bool {
        let Some(c) = self.undo.pop() else { return false };
        self.swap(c.at, end(c.at, &c.put), &c.out);
        (self.caret, self.anchor) = c.before;
        self.redo.push(c);
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(mut c) = self.redo.pop() else { return false };
        self.swap(c.at, end(c.at, &c.out), &c.put);
        self.caret = end(c.at, &c.put);
        self.anchor = self.caret;
        c.typing = false;
        self.undo.push(c);
        true
    }

    pub fn insert(&mut self, s: &str) {
        let s: String = s.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        let (a, b) = self.selection();
        self.change(a, b, &s, len(&s) == 1);
    }
    pub fn delete(&mut self) -> bool {
        let (a, b) = self.selection();
        self.change(a, b, "", false);
        a != b
    }
    pub fn read_line(&self, i: usize) -> md::Line {
        // Good enough for lists, which are never inside code that somebody means to be a list.
        let mut open = md::Open::default();
        let mut l = md::Line::default();
        for (n, s) in self.lines[..=i].iter().enumerate() {
            l = md::line(s, &mut open, n == 0);
        }
        l
    }
    /// Enter goes on with a list, and ends it on an item without a text.
    pub fn enter(&mut self) {
        let (a, b) = self.selection();
        let l = self.read_line(a.line);
        if a != b || !(l.listed() || l.kind == md::Kind::Quote) || a.col < l.lead {
            return self.change(a, b, "\n", false);
        }
        let s = &self.lines[a.line];
        if len(s) == l.lead {
            return self.change(pos(a.line, 0), a, "", false);
        }
        let lead: String = s.chars().take(l.lead).collect();
        let lead = match l.kind {
            md::Kind::Number => {
                let digits: String = lead.chars().filter(|c| c.is_ascii_digit()).collect();
                lead.replacen(&digits, &(digits.parse::<u64>().unwrap_or(0) + 1).to_string(), 1)
            }
            md::Kind::Task(_) => lead.replacen("[x]", "[ ]", 1).replacen("[X]", "[ ]", 1),
            _ => lead,
        };
        self.change(a, b, &format!("\n{lead}"), false);
    }
    pub fn left(&self, p: Pos, word: bool) -> Pos {
        if p.col == 0 {
            return if p.line == 0 { p } else { pos(p.line - 1, self.len(p.line - 1)) };
        }
        if !word {
            return pos(p.line, p.col - 1);
        }
        let c: Vec<char> = self.lines[p.line].chars().collect();
        let mut i = p.col;
        while i > 0 && c[i - 1].is_whitespace() {
            i -= 1;
        }
        let kind = |x: char| x.is_alphanumeric() || x == '_';
        let k = i > 0 && kind(c[i - 1]);
        while i > 0 && !c[i - 1].is_whitespace() && kind(c[i - 1]) == k {
            i -= 1;
        }
        pos(p.line, i)
    }
    pub fn right(&self, p: Pos, word: bool) -> Pos {
        let c: Vec<char> = self.lines[p.line].chars().collect();
        if p.col >= c.len() {
            return if p.line + 1 == self.lines.len() { p } else { pos(p.line + 1, 0) };
        }
        if !word {
            return pos(p.line, p.col + 1);
        }
        let kind = |x: char| x.is_alphanumeric() || x == '_';
        let (mut i, k) = (p.col, kind(c[p.col]));
        while i < c.len() && !c[i].is_whitespace() && kind(c[i]) == k {
            i += 1;
        }
        while i < c.len() && c[i].is_whitespace() {
            i += 1;
        }
        pos(p.line, i)
    }
    pub fn backspace(&mut self, word: bool) {
        if self.delete() {
            return;
        }
        let at = self.caret;
        let l = self.read_line(at.line);
        // The dot or the box of an item goes at once.
        let to = if l.lead > 0 && at.col <= l.lead && at.col > 0 { pos(at.line, 0) } else { self.left(at, word) };
        self.change(to, at, "", false);
    }
    pub fn delete_right(&mut self, word: bool) {
        if !self.delete() {
            let at = self.caret;
            self.change(at, self.right(at, word), "", false);
        }
    }
    /// Tab in a list, and the way back.
    pub fn indent(&mut self, back: bool) {
        let (a, b) = self.selection();
        if !back && a.line == b.line && !self.read_line(a.line).listed() {
            return self.insert("    ");
        }
        self.lines_of(|s| {
            if back {
                let n = s.chars().take(4).take_while(|c| *c == ' ').count().max(s.starts_with('\t') as usize);
                s[n..].to_string()
            } else if s.is_empty() {
                String::new()
            } else {
                format!("    {s}")
            }
        });
    }
    /// Change every line that is selected.
    fn lines_of(&mut self, f: impl Fn(&str) -> String) {
        let (a, b) = self.selection();
        let (caret, anchor) = (self.caret, self.anchor);
        let grown = |n: &Note, p: Pos, was: usize| pos(p.line, (p.col + n.len(p.line)).saturating_sub(was));
        let was = (self.len(caret.line), self.len(anchor.line));
        let new: Vec<String> = self.lines[a.line..=b.line].iter().map(|s| f(s)).collect();
        self.change(pos(a.line, 0), pos(b.line, self.len(b.line)), &new.join("\n"), false);
        self.caret = self.clamp(grown(self, caret, was.0));
        self.anchor = self.clamp(grown(self, anchor, was.1));
    }
    /// Turn lines into tasks; those that are get done, or not.
    pub fn task(&mut self) {
        self.lines_of(|s| {
            let l = md::line(s, &mut md::Open::default(), false);
            match l.kind {
                md::Kind::Task(done) => ticked(s, !done),
                _ if l.listed() => {
                    let at = byte(s, l.lead);
                    format!("{}- [ ] {}", &s[..s.len() - s.trim_start().len()], &s[at..])
                }
                _ => format!("- [ ] {s}"),
            }
        });
    }
    /// A click on the box of a task.
    pub fn tick(&mut self, line: usize) {
        if let md::Kind::Task(done) = self.read_line(line).kind {
            let (caret, anchor) = (self.caret, self.anchor);
            let new = ticked(&self.lines[line], !done);
            self.change(pos(line, 0), pos(line, self.len(line)), &new, false);
            (self.caret, self.anchor) = (caret, anchor);
        }
    }
    /// Put signs around the selection, or the word at the caret, or take them away.
    pub fn around(&mut self, sign: &str) {
        let (mut a, mut b) = self.selection();
        if a.line != b.line {
            return;
        }
        let c: Vec<char> = self.lines[a.line].chars().collect();
        if a == b {
            let letter = |x: &char| x.is_alphanumeric() || *x == '_';
            while a.col > 0 && letter(&c[a.col - 1]) {
                a.col -= 1;
            }
            while b.col < c.len() && letter(&c[b.col]) {
                b.col += 1;
            }
        }
        let n = len(sign);
        let s: Vec<char> = sign.chars().collect();
        let inner = self.between(a, b);
        let outside = a.col >= n && c[a.col - n..a.col] == s[..] && c[b.col..].starts_with(&s) && !(n == 1 && a.col >= 2 && c[a.col - 2] == s[0] && (a.col < 3 || c[a.col - 3] != s[0]));
        let (from, to, new, shift) = if outside { (pos(a.line, a.col - n), pos(b.line, b.col + n), inner.clone(), 0) } else { (a, b, format!("{sign}{inner}{sign}"), n) };
        self.change(from, to, &new, false);
        self.anchor = pos(from.line, from.col + shift);
        self.caret = pos(from.line, from.col + shift + len(&inner));
    }
    /// The selection becomes a link to a note of that name.
    pub fn link(&mut self) {
        let (a, b) = self.selection();
        if a.line == b.line {
            let s = self.between(a, b);
            self.change(a, b, &format!("[[{s}]]"), false);
            self.place(pos(a.line, a.col + 2 + len(&s)), false);
        }
    }
    /// Another program wrote to the file, and there is nothing new of ours.
    pub fn renew(&mut self, p: &Path) -> Result<(), String> {
        let new = Note::read(p)?;
        let (caret, anchor) = (self.caret, self.anchor);
        *self = new;
        (self.caret, self.anchor) = (self.clamp(caret), self.clamp(anchor));
        Ok(())
    }
    /// The next place with this text, after the caret and then from the top.
    pub fn find(&mut self, what: &str) -> bool {
        let low = |s: &str| s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect::<Vec<char>>();
        let w = low(what);
        if w.is_empty() {
            return false;
        }
        let (n, from) = (self.lines.len(), self.selection().1);
        for k in 0..=n {
            let i = (from.line + k) % n;
            let l = low(&self.lines[i]);
            let start = if k == 0 { from.col } else { 0 };
            if let Some(c) = (start..(l.len() + 1).saturating_sub(w.len())).find(|c| l[*c..].starts_with(&w)) {
                self.place(pos(i, c), false);
                self.place(pos(i, c + w.len()), true);
                return true;
            }
        }
        false
    }
    /// The word at a place.
    pub fn word(&self, p: Pos) -> (Pos, Pos) {
        let c: Vec<char> = self.lines[p.line].chars().collect();
        let letter = |i: usize| c.get(i).is_some_and(|x| x.is_alphanumeric() || *x == '_');
        let (mut a, mut b) = (p.col, p.col);
        while a > 0 && letter(a - 1) {
            a -= 1;
        }
        while letter(b) {
            b += 1;
        }
        (pos(p.line, a), pos(p.line, b))
    }
    pub fn words(&self) -> usize {
        self.lines.iter().map(|l| l.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()).sum()
    }
}

fn ticked(s: &str, done: bool) -> String {
    let at = s.find('[').unwrap_or(0);
    format!("{}[{}]{}", &s[..at], if done { 'x' } else { ' ' }, &s[at + 3..])
}
/// A free name next to a file.
fn beside(p: &Path) -> PathBuf {
    let (stem, ext) = (p.file_stem().unwrap_or_default().to_string_lossy(), p.extension().unwrap_or_default().to_string_lossy());
    let name = |n: usize| if n == 1 { format!("{stem} (my changes).{ext}") } else { format!("{stem} (my changes {n}).{ext}") };
    (1..).map(|n| p.with_file_name(name(n))).find(|p| !p.exists()).unwrap_or_default()
}
/// The new file takes the place of the old one, and keeps what Windows knows about it.
fn swap_in(old: &Path, new: &Path) -> std::io::Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Storage::FileSystem::{ReplaceFileW, REPLACE_FILE_FLAGS};
    let done = unsafe { ReplaceFileW(&HSTRING::from(old.as_os_str()), &HSTRING::from(new.as_os_str()), PCWSTR::null(), REPLACE_FILE_FLAGS(0), None, None) };
    // Some drives in the network cannot do that.
    if done.is_ok() {
        Ok(())
    } else {
        std::fs::rename(new, old)
    }
}
/// Replace what is in a file at once, so that it is either the old or the new.
fn put(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    // Of a link, the file it leads to.
    let real = if p.is_symlink() { p.canonicalize()? } else { p.to_path_buf() };
    let p = &real;
    if !p.exists() {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(p)?;
        return f.write_all(bytes);
    }
    let tmp = p.with_file_name(format!(".{}.{}.tmp", p.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let done = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        swap_in(p, &tmp)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(s: &str, line: usize, col: usize) -> Note {
        let mut n = Note::new(s);
        n.place(pos(line, col), false);
        n
    }
    #[test]
    fn typing_and_taking_it_back() {
        let mut n = Note::new("");
        for c in "żółw and".chars() {
            n.insert(&c.to_string());
        }
        n.enter();
        n.insert("two\r\nthree");
        assert_eq!(n.text(), "żółw and\ntwo\nthree");
        assert_eq!(n.caret, pos(2, 5));
        n.undo();
        n.undo();
        assert_eq!(n.text(), "żółw and");
        n.undo();
        assert_eq!(n.text(), "żółw ");
        while n.redo() {}
        assert_eq!(n.text(), "żółw and\ntwo\nthree");
        while n.undo() {}
        assert_eq!((n.text().as_str(), n.caret), ("", pos(0, 0)));
    }
    #[test]
    fn deleting_over_lines() {
        let mut n = at("one\ntwo\nthree", 0, 1);
        n.place(pos(2, 2), true);
        assert_eq!(n.selected(), "ne\ntwo\nth");
        n.backspace(false);
        assert_eq!(n.text(), "oree");
        n.undo();
        n.place(pos(1, 0), false);
        n.backspace(false);
        assert_eq!((n.text().as_str(), n.caret), ("onetwo\nthree", pos(0, 3)));
        n.delete_right(true);
        assert_eq!(n.text(), "one\nthree");
        n.delete_right(false);
        assert_eq!(n.text(), "onethree");
    }
    #[test]
    fn lists_go_on() {
        let mut n = at("- [x] a", 0, 7);
        n.enter();
        assert_eq!((n.text().as_str(), n.caret), ("- [x] a\n- [ ] ", pos(1, 6)));
        n.enter();
        assert_eq!((n.text().as_str(), n.caret), ("- [x] a\n", pos(1, 0)));
        let mut n = at("  9. a", 0, 6);
        n.enter();
        assert_eq!(n.lines[1], "  10. ");
        n.backspace(false);
        assert_eq!(n.lines[1], "");
        let mut n = at("- a", 0, 3);
        n.indent(false);
        assert_eq!((n.text().as_str(), n.caret), ("    - a", pos(0, 7)));
        n.indent(true);
        assert_eq!((n.text().as_str(), n.caret), ("- a", pos(0, 3)));
        n.task();
        assert_eq!(n.text(), "- [ ] a");
        n.tick(0);
        assert_eq!(n.text(), "- [x] a");
        n.undo();
        n.undo();
        assert_eq!(n.text(), "- a");
    }
    #[test]
    fn signs_around_a_word() {
        let mut n = at("a word", 0, 4);
        n.around("**");
        assert_eq!((n.text().as_str(), n.selected().as_str()), ("a **word**", "word"));
        n.around("*");
        assert_eq!(n.text(), "a ***word***");
        n.around("*");
        n.around("**");
        assert_eq!(n.text(), "a word");
        n.link();
        assert_eq!((n.text().as_str(), n.caret), ("a [[word]]", pos(0, 8)));
    }
    #[test]
    fn files_come_back_as_they_were() {
        for t in ["", "a", "a\n", "a\r\nb\r\n", "\u{feff}a\r\nb", "a\r\nb\nc\r\n", "\n\n"] {
            assert_eq!(Note::new(t).text(), t, "{t:?}");
        }
        assert_eq!(Note::new("a\r\nb").lines, ["a", "b"]);
    }
    #[test]
    fn saving_never_loses_anything() {
        let d = std::env::temp_dir().join(format!("smooth-explorer-note-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.md");
        assert!(Note::read(&p).is_err());
        std::fs::write(&p, "").unwrap();
        let mut n = Note::read(&p).unwrap();
        n.insert("one");
        assert_eq!(n.save(&p), Ok(None));
        n.insert(" two");
        assert!(n.changed());
        assert_eq!(n.save(&p), Ok(None));
        assert!(!n.changed());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "one two");
        // Another program writes, and we have something new as well.
        std::fs::write(&p, "theirs, longer").unwrap();
        n.insert(" three");
        let ours = n.save(&p).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "theirs, longer");
        assert_eq!(std::fs::read_to_string(&ours).unwrap(), "one two three");
        // Nothing of ours is left lying around.
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        std::fs::write(&p, [0xff, 0xfe, 0x00]).unwrap();
        assert!(Note::read(&p).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}

//! A note as it is laid out: every line of the file is a block, with the signs of Markdown hidden except where the
//! caret is. Only what changed is laid out again.
use crate::md::{self, Kind, Link, Look, Open};
use crate::note::{pos, Note, Pos};
use smooth_compose::painter::Shared;
use smooth_compose::{Rich, Run};
use smooth_core::{rect, Rect};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

const PAD: f32 = 28.0;
const NEXT: f32 = 18.0;
/// Longer lines are hard to read.
const WIDEST: f32 = 760.0;
const PICTURE: f32 = 260.0;

pub struct Block {
    pub kind: Kind,
    pub text: Rich,
    /// The look of every run.
    pub looks: Vec<Look>,
    pub links: Vec<Link>,
    /// For every letter shown, which one it is in the file; and the end.
    map: Vec<usize>,
    /// From the left edge of the page to the text.
    pub left: f32,
    /// Instead of the letters that begin the line.
    pub lead: Option<String>,
    pub picture: Option<PathBuf>,
    pub y: f32,
    pub h: f32,
    /// Room above the text, inside the block.
    pub top: f32,
    key: u64,
}
impl Block {
    fn shown(&self, col: usize) -> usize {
        self.map.iter().position(|c| *c >= col).unwrap_or(self.map.len() - 1)
    }
    pub fn code(&self) -> bool {
        matches!(self.kind, Kind::Code | Kind::Fence)
    }
    /// Where the box of a task is, or the dot.
    pub fn mark(&self) -> Rect {
        rect(self.left - 24.0, self.y + self.top + 4.0, 16.0, 16.0)
    }
}

#[derive(Default)]
pub struct Page {
    pub note: Note,
    /// Only to be read: no caret, and no signs anywhere.
    pub read: bool,
    pub blocks: Vec<Block>,
    pub high: f32,
    /// The page inside the island: from where, and how wide.
    pub x: f32,
    pub w: f32,
    /// Room on both sides.
    pad: f32,
    /// Going up and down keeps to this.
    goal: Option<f32>,
    /// Headings: how deep, what, and in which line.
    pub outline: Vec<(u8, String, usize)>,
    pub words: usize,
    /// It could not be written, and somebody has been told.
    pub stuck: bool,
}

pub enum On {
    Text(Pos),
    Link(Link, Pos),
    Task(usize),
}

impl Page {
    pub fn new(note: Note) -> Page {
        Page { words: note.words(), note, pad: PAD, ..Default::default() }
    }
    /// To be read next to the files.
    pub fn beside(note: Note) -> Page {
        Page { read: true, pad: NEXT, ..Page::new(note) }
    }
    /// Next to the files there is less room around it.
    pub fn narrow(&mut self, on: bool) {
        self.pad = if on { NEXT } else { PAD };
    }
    pub fn lay(&mut self, sh: &Shared, width: f32, path: &Path) {
        let w = (width - 2.0 * self.pad).clamp(120.0, WIDEST);
        self.x = ((width - w) / 2.0).round();
        if self.w != w {
            self.blocks.clear();
            self.w = w;
        }
        let mut old: HashMap<u64, Vec<Block>> = HashMap::new();
        for b in self.blocks.drain(..) {
            old.entry(b.key).or_default().push(b);
        }
        self.outline.clear();
        let (mut open, mut y, mut before) = (Open::default(), 12.0, Kind::Text);
        for (i, s) in self.note.lines.iter().enumerate() {
            let was = open.clone();
            let l = md::line(s, &mut open, i == 0);
            if let Kind::Head(n) = l.kind {
                self.outline.push((n, md::plain(s, &l), i));
            }
            let here = !self.read && self.note.caret.line == i;
            // The caret among the signs that begin a line shows them.
            let raw = here && self.note.caret.col < l.lead;
            let mut h = DefaultHasher::new();
            (s, &was, i == 0, here, raw).hash(&mut h);
            let key = h.finish();
            let kept = old.get_mut(&key).and_then(Vec::pop);
            let Some(mut b) = kept.or_else(|| block(sh, s, l, here, raw, w, path)) else { continue };
            b.key = key;
            b.top = match b.kind {
                Kind::Head(1 | 2) if i > 0 => 8.0,
                Kind::Head(_) if i > 0 => 4.0,
                Kind::Code | Kind::Fence if !matches!(before, Kind::Code | Kind::Fence) => 8.0,
                _ => 0.0,
            };
            let code_ends = b.kind == Kind::Fence && open == Open::default();
            b.h = b.top + if b.picture.is_some() { PICTURE + 12.0 } else { b.text.h } + if matches!(b.kind, Kind::Head(_)) || code_ends { 6.0 } else { 2.0 };
            b.y = y;
            y += b.h;
            before = b.kind;
            self.blocks.push(b);
        }
        self.high = y + 12.0;
    }
    /// Lines between two heights.
    pub fn between(&self, top: f32, bottom: f32) -> std::ops::Range<usize> {
        let a = self.blocks.partition_point(|b| b.y + b.h <= top);
        a..self.blocks.partition_point(|b| b.y < bottom).max(a)
    }
    /// A place in the text: from the left of the page and the top, and how high its line is.
    pub fn spot(&self, p: Pos) -> (f32, f32, f32) {
        let Some(b) = self.blocks.get(p.line) else { return (0.0, 0.0, 20.0) };
        let (x, y, h) = b.text.caret(b.shown(p.col));
        (b.left + x, b.y + b.top + y, h)
    }
    /// Boxes behind letters of a line, on the page.
    pub fn boxes(&self, line: usize, from: usize, to: usize) -> Vec<Rect> {
        let b = &self.blocks[line];
        b.text.boxes(b.shown(from), b.shown(to)).into_iter().map(|r| r.offset(b.left, b.y + b.top)).collect()
    }
    fn near(&self, x: f32, y: f32) -> Pos {
        let i = self.blocks.partition_point(|b| b.y + b.h <= y).min(self.blocks.len().saturating_sub(1));
        let Some(b) = self.blocks.get(i) else { return Pos::default() };
        let at = b.text.hit(x - b.left, (y - b.y - b.top).clamp(0.0, (b.text.h - 1.0).max(0.0)));
        pos(i, b.map[at.min(b.map.len() - 1)])
    }
    /// What is under the pointer. `x` is from the left of the page.
    pub fn on(&self, x: f32, y: f32) -> On {
        let p = self.near(x, y);
        let Some(b) = self.blocks.get(p.line) else { return On::Text(p) };
        if matches!(b.kind, Kind::Task(_)) && b.lead.is_some() && b.mark().inset(-4.0, -4.0).contains(x, y) {
            return On::Task(p.line);
        }
        let mut n = 0;
        for (k, r) in b.looks.iter().zip(b.text.lengths()) {
            let to = n + r;
            if k.link > 0 && b.text.boxes(n, to).iter().any(|r| r.offset(b.left, b.y + b.top).contains(x, y)) {
                return On::Link(b.links[k.link as usize - 1].clone(), p);
            }
            n = to;
        }
        On::Text(p)
    }
    /// Up and down go by what is seen, not by the lines of the file.
    pub fn up_down(&mut self, by: f32, select: bool) {
        let (x, y, h) = self.spot(self.note.caret);
        let x = self.goal.unwrap_or(x);
        let to = if by < 0.0 { y - 6.0 + by + 1.0 } else { y + h + 6.0 + by - 1.0 };
        let p = if to < self.blocks.first().map_or(0.0, |b| b.y) {
            Pos::default()
        } else if to >= self.blocks.last().map_or(0.0, |b| b.y + b.h) {
            self.note.last()
        } else {
            self.near(x, to)
        };
        self.note.place(p, select);
        self.goal = Some(x);
    }
    /// To the beginning or the end of what is seen as one line.
    pub fn edge(&mut self, end: bool, select: bool) {
        let at = self.note.caret;
        let (_, y, h) = self.spot(at);
        let lead = self.note.read_line(at.line).lead;
        let mut p = self.near(if end { 1e5 } else { -1e5 }, y + h / 2.0);
        if end && p.line == at.line && self.blocks.get(at.line).is_some_and(|b| y + h >= b.y + b.top + b.text.h - 1.0) {
            p.col = self.note.len(at.line);
        }
        // First to the text, and then to the signs before it.
        if !end && p.col <= lead {
            p.col = if at.col == lead { 0 } else { lead };
        }
        self.note.place(p, select);
        self.goal = None;
    }
    pub fn free(&mut self) {
        self.goal = None;
    }
}

fn block(sh: &Shared, s: &str, l: md::Line, here: bool, raw: bool, w: f32, note: &Path) -> Option<Block> {
    let (size, weight, line) = match l.kind {
        Kind::Head(n) => ([27.0, 22.0, 19.0, 17.0, 15.5, 15.0][n as usize - 1], 700, [38.0, 32.0, 28.0, 26.0, 25.0, 25.0][n as usize - 1]),
        Kind::Code | Kind::Table => (13.5, 400, 21.0),
        Kind::Fence if !here => (11.0, 400, 14.0),
        Kind::Fence => (13.5, 400, 21.0),
        _ => (15.0, 400, 25.0),
    };
    let mono = matches!(l.kind, Kind::Code | Kind::Fence | Kind::Table);
    let picture = (l.kind == Kind::Picture && !here).then(|| find(note, l.links.first()?)).flatten();
    let lead: String = s.chars().take(l.lead).collect();
    let drawn = l.lead > 0 && !raw;
    let (mut text, mut map, mut looks, mut runs) = (String::new(), vec![], vec![], Vec::<Run>::new());
    for (i, (c, k)) in s.chars().zip(&l.looks).enumerate() {
        let sign = k.bits & md::SIGN != 0;
        // What begins a list is drawn. Other signs show where the caret is.
        if sign && if i < l.lead { drawn } else { !here } {
            continue;
        }
        text.push(c);
        map.push(i);
        if looks.last() == Some(k) {
            runs.last_mut()?.letters += 1;
            continue;
        }
        let code = k.bits & md::CODE != 0;
        looks.push(*k);
        runs.push(Run {
            letters: 1,
            size: if code && !mono { size * 0.9 } else { size },
            weight: if k.bits & md::BOLD != 0 { 700 } else { weight },
            italic: k.bits & md::ITALIC != 0,
            mono: mono || code,
            strike: k.bits & md::STRIKE != 0,
            under: k.link > 0 && !sign,
        });
    }
    map.push(s.chars().count());
    if runs.is_empty() {
        runs.push(Run { letters: 0, size, weight, italic: false, mono, strike: false, under: false });
        looks.push(Look::default());
    }
    let left = match l.kind {
        Kind::Quote if drawn => 18.0,
        Kind::Code | Kind::Fence => 16.0,
        _ if l.listed() && drawn => 28.0 + l.depth as f32 * 12.0,
        _ => 0.0,
    };
    let text = sh.rich(&text, &runs, w - left - if mono { 16.0 } else { 0.0 }, line).ok()?;
    Some(Block { kind: l.kind, text, looks, links: l.links, map, left, lead: drawn.then_some(lead), picture, y: 0.0, h: 0.0, top: 0.0, key: 0 })
}

/// The file of a picture in a note.
fn find(note: &Path, l: &Link) -> Option<PathBuf> {
    let name = match l {
        Link::Note(n) => n.clone(),
        Link::Web(w) if w.contains("://") => return None,
        Link::Web(w) => w.replace("%20", " "),
    };
    let name = name.replace('/', "\\");
    let dir = note.parent()?;
    let root = crate::vault::root(note);
    [dir.join(&name), root.join(&name), root.join("attachments").join(&name)].into_iter().find(|p| !p.starts_with(r"\\") && p.is_file())
}

//! What the islands look like. Every function paints one and says, in the same pass, what can be clicked.
use crate::disk::{Key, Pictures};
use crate::md::{self, Kind, Link};
use crate::model::*;
use crate::note::pos;
use crate::page::Page;
use crate::vault::{self, Vault};
use serde::{Deserialize, Serialize};
use smooth_compose::{Align, Bitmap, Painter, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::edit::TextBox;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Glyphs of Segoe Fluent Icons.
pub mod g {
    pub const BACK: char = '\u{E72B}';
    pub const FORWARD: char = '\u{E72A}';
    pub const UP: char = '\u{E74A}';
    pub const REFRESH: char = '\u{E72C}';
    pub const SEARCH: char = '\u{E721}';
    pub const CLOSE: char = '\u{E711}';
    pub const ADD: char = '\u{E710}';
    pub const RIGHT: char = '\u{E76C}';
    pub const DOWN: char = '\u{E70D}';
    pub const RISE: char = '\u{E70E}';
    pub const HOME: char = '\u{E80F}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const COMPUTER: char = '\u{E7F4}';
    pub const DISK: char = '\u{EDA2}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8A5}';
    pub const GRID: char = '\u{F0E2}';
    pub const LIST: char = '\u{E8FD}';
    pub const SORT: char = '\u{E8CB}';
    pub const PANE: char = '\u{E90D}';
    pub const CHECK: char = '\u{E73E}';
    pub const OPEN: char = '\u{E8E5}';
    pub const COPY: char = '\u{E8C8}';
    pub const LINK: char = '\u{E71B}';
    pub const REVEAL: char = '\u{EC50}';
    pub const INFO: char = '\u{E946}';
    pub const TAB: char = '\u{E8A7}';
    pub const EYE: char = '\u{E890}';
    pub const CUT: char = '\u{E8C6}';
    pub const PASTE: char = '\u{E77F}';
    pub const RENAME: char = '\u{E8AC}';
    pub const DELETE: char = '\u{E74D}';
    pub const UNDO: char = '\u{E7A7}';
    pub const NEW_FOLDER: char = '\u{E8F4}';
    pub const MIN: char = '\u{E921}';
    pub const MAX: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const SHUT: char = '\u{E8BB}';
    pub const NOTE: char = '\u{E70B}';
    pub const BOLD: char = '\u{E8DD}';
    pub const ITALIC: char = '\u{E8DB}';
    pub const TASK: char = '\u{E73A}';
    pub const CODE: char = '\u{E943}';
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Isle {
    Tabs,
    Address,
    Search,
    Buttons,
    Side,
    Files,
    Details,
    Pill,
    /// What was just done, and a way back.
    Note,
    /// Over the name of a file, while it gets another.
    Name,
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Address,
    Search,
    Name,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Tab(usize),
    CloseTab(usize),
    NewTab,
    Back,
    Forward,
    Up,
    Refresh,
    Go(Place),
    Edit(Field),
    ClearSearch,
    Minimise,
    Maximise,
    Quit,
    SortMenu,
    Sort(Sort),
    Grid(bool),
    Details,
    Hidden,
    Open,
    OpenInTab,
    Copy,
    Cut,
    Paste,
    Rename,
    Delete,
    NewFolder,
    Undo,
    CopyPath,
    Reveal,
    Properties,
    NewNote,
    /// Only read a note, or write as well.
    Read(bool),
    /// Signs around what is selected.
    Around(&'static str),
    NoteLink,
    Task,
    SelectAll,
    /// To a line of a note.
    Line(usize),
    /// Whether other programs open folders here.
    Default,
    Deselect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Corner radius of the highlight under the pointer.
    pub glow: f32,
}

/// What is remembered from one time to the next.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub place: String,
    pub grid: bool,
    pub icon: f32,
    pub details: bool,
    pub hidden: bool,
    pub sort: Sort,
    pub down: bool,
    /// Left, top, right, bottom of the window when it is not maximised.
    pub window: Option<[i32; 4]>,
    pub maximised: bool,
    pub accent: String,
}
impl Default for Kept {
    fn default() -> Self {
        Kept { place: String::new(), grid: true, icon: 72.0, details: true, hidden: false, sort: Sort::Name, down: false, window: None, maximised: false, accent: "#8b7cff".into() }
    }
}

/// The pictures there are, and those somebody has been asked to draw.
pub struct Pics {
    have: HashMap<Key, Option<Rc<Bitmap>>>,
    asked: HashSet<Key>,
    /// What the painting since the last look had to do without.
    pub missed: Vec<Key>,
    work: Pictures,
}
impl Pics {
    pub fn new(work: Pictures) -> Pics {
        Pics { have: HashMap::new(), asked: HashSet::new(), missed: vec![], work }
    }
    fn get(&mut self, e: &Entry, px: u32) -> Option<Rc<Bitmap>> {
        let key = (format!("{}|{}", e.path.display(), e.modified), px);
        if let Some(b) = self.have.get(&key) {
            return b.clone();
        }
        if self.asked.insert(key.clone()) {
            self.work.ask(key.clone(), e.path.clone());
        }
        self.missed.push(key);
        None
    }
    pub fn put(&mut self, key: Key, b: Option<Rc<Bitmap>>) {
        self.asked.remove(&key);
        self.have.insert(key, b);
    }
    /// Somewhere else now: what nobody waits for is not drawn, and old pictures go when there are many.
    pub fn moved_on(&mut self) {
        const MANY: usize = 500;
        for k in self.work.forget() {
            self.asked.remove(&k);
        }
        if self.have.len() > MANY {
            self.have.clear();
        }
    }
}

pub struct State {
    pub tabs: Vec<Tab>,
    pub now: usize,
    pub kept: Kept,
    pub pal: Palette,
    pub motion: Motion,
    pub h24: bool,
    /// Local seconds, for "Today".
    pub clock: i64,
    pub drives: Vec<Entry>,
    pub known: Vec<Entry>,
    pub edit: Option<(Field, TextBox)>,
    /// Said for a moment, and whether it can be undone.
    pub note: Option<(String, bool)>,
    /// Waiting to be moved somewhere else.
    pub cut: HashSet<PathBuf>,
    /// Folders Windows and its programs count on.
    pub firm: Vec<PathBuf>,
    pub hover: Option<(Isle, usize)>,
    pub maximised: bool,
    pub side_scroll: f32,
    pub pics: RefCell<Pics>,
    /// The notes that tabs show.
    pub pages: HashMap<PathBuf, Page>,
    pub vault: Vault,
}
impl State {
    /// The note in front.
    pub fn page(&self) -> Option<&Page> {
        self.pages.get(self.tab().place.note()?)
    }
    pub fn writing(&self) -> bool {
        self.page().is_some_and(|p| !p.read)
    }
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.now]
    }
    pub fn grid(&self, w: f32) -> Grid {
        let n = self.tab().shown.len();
        if self.kept.grid {
            Grid::icons(w, self.kept.icon, n)
        } else {
            Grid::list(w, n)
        }
    }
    /// Whether something can be moved, renamed and deleted. Drives and the user's own main folders stay.
    pub fn loose(&self, e: &Entry) -> bool {
        e.space.is_none() && self.loose_path(&e.path)
    }
    pub fn loose_path(&self, p: &Path) -> bool {
        p.parent().is_some() && !self.known.iter().map(|k| &k.path).chain(&self.firm).any(|k| crate::ops::same(k, p))
    }
    /// How much of the files island is above the files.
    pub fn head(&self) -> f32 {
        if self.kept.grid || self.tab().place.note().is_some() {
            56.0
        } else {
            84.0
        }
    }
}

pub struct Board<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub st: &'a State,
    pub spots: Vec<Spot>,
    pub caret: Option<Rect>,
    /// Where the text being typed starts, which is outside when it is long.
    pub text_x: f32,
}

const fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle { size, weight, align, color, wrap: false }
}

impl Board<'_, '_> {
    fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, style(size, weight, color, Align::Left));
    }
    fn right(&self, s: &str, r: Rect, size: f32, color: Color) {
        self.p.text(s, r, style(size, 400, color, Align::Right));
    }
    fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, style(size, weight, color, Align::Center));
    }
    fn spot(&mut self, r: Rect, glow: f32, act: Act) {
        self.spots.push(Spot { r, act, glow });
    }
    /// A glyph that can be clicked, or a faint one that cannot.
    fn button(&mut self, glyph: char, r: Rect, size: f32, on: bool, act: Act) {
        let c = self.st.pal;
        self.p.icon(glyph, r, size, if on { c.text } else { c.faint.alpha(c.faint.a * 0.6) });
        if on {
            self.spot(r, 10.0, act);
        }
    }
    fn picture(&self, e: &Entry, a: Rect, opacity: f32, radius: f32) {
        let side = a.w.max(a.h);
        // A few sizes only, so that a picture serves in more than one place.
        let px = [32, 48, 64, 96, 128, 192, 256, 384, 512, 768].into_iter().find(|s| *s as f32 >= side * self.p.scale - 1.0).unwrap_or(1024);
        match self.st.pics.borrow_mut().get(e, px) {
            Some(b) if e.pictured() && radius > 0.0 => {
                let k = (a.w / b.w as f32).min(a.h / b.h as f32);
                self.p.image(&b, a.center(b.w as f32 * k, b.h as f32 * k), radius, opacity);
            }
            Some(b) => self.p.image_fit(&b, a, opacity),
            None => self.p.icon(
                if e.space.is_some() {
                    g::DISK
                } else if e.dir {
                    g::FOLDER
                } else {
                    g::FILE
                },
                a,
                (side * 0.5).min(40.0),
                self.st.pal.faint,
            ),
        }
    }
    /// A line of text that is being typed. `r` is where the text may be.
    fn typing(&mut self, t: &TextBox, r: Rect, size: f32, empty: &str) {
        let c = self.st.pal;
        let w = |s: &str| self.p.measure(s, size, 400);
        let at = w(&t.before(t.caret));
        // Long text moves aside, so that the caret can be seen.
        let shift = (at - r.w + 2.0).max(0.0);
        let (a, b) = t.selection();
        let (xa, xb) = (w(&t.before(a)), w(&t.before(b)));
        let whole = w(&t.text) + 2.0;
        self.p.clip(r);
        if a != b {
            self.p.fill(rect(r.x + xa - shift, r.cy() - size * 0.8, xb - xa, size * 1.6), 4.0, c.accent.alpha(0.45));
        }
        if t.is_empty() {
            self.text(empty, r, size, 400, c.faint);
        } else {
            self.text(&t.text, rect(r.x - shift, r.y, whole, r.h), size, 400, c.text);
        }
        self.p.unclip();
        self.text_x = r.x - shift;
        self.caret = Some(rect(r.x + at - shift, r.cy() - size * 0.65, 1.5, size * 1.3));
    }

    pub fn tabs(&mut self) {
        let (c, a) = (self.st.pal, self.p.area().inset(7.0, 7.0));
        let n = self.st.tabs.len();
        let room = a.w - TAB_PLUS + 6.0;
        let each = (room / n as f32).min(TAB);
        for (i, t) in self.st.tabs.iter().enumerate() {
            let r = rect(a.x + i as f32 * each, a.y, each - 4.0, a.h);
            if r.w < 14.0 {
                let none = Spot { r: Rect::default(), act: Act::Tab(i), glow: 0.0 };
                self.spots.extend([none.clone(), none]);
                continue;
            }
            let on = i == self.st.now;
            if on {
                self.p.fill(r, 19.0, c.raised);
            }
            self.spot(r, 19.0, Act::Tab(i));
            let cross = on && r.w > 62.0 || matches!(self.st.hover, Some((Isle::Tabs, s)) if s / 2 == i) && r.w > 90.0;
            let mut text = rect(r.x + 12.0, r.y, r.w - 20.0, r.h);
            if r.w > 84.0 {
                let icon = text.cut_left(24.0);
                self.place_icon(&t.place, rect(icon.x, icon.cy() - 9.0, 18.0, 18.0));
            }
            if cross {
                text.w -= 20.0;
            }
            self.text(&t.place.title(), text, 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
            let x = rect(r.right() - 30.0, r.cy() - 12.0, 24.0, 24.0);
            if cross {
                self.p.icon(g::CLOSE, x, 10.0, c.dim);
                self.spot(x, 12.0, Act::CloseTab(i));
            } else {
                // Two spots for every tab, so that their numbers tell which one it is.
                self.spot(rect(0.0, 0.0, 0.0, 0.0), 0.0, Act::Tab(i));
            }
        }
        let plus = rect(a.x + n as f32 * each + 1.0, a.cy() - 17.0, 34.0, 34.0);
        self.button(g::ADD, plus, 13.0, true, Act::NewTab);
    }

    fn place_icon(&self, p: &Place, r: Rect) {
        let (c, size) = (self.st.pal, (r.h * 0.84).min(64.0));
        match p {
            Place::Home => self.p.icon(g::HOME, r, size, c.text),
            Place::Gallery => self.p.icon(g::PICTURE, r, size, c.text),
            Place::Computer => self.p.icon(g::COMPUTER, r, size, c.text),
            Place::Note(_) => self.p.icon(g::NOTE, r, size, c.text),
            Place::Folder(p) => self.picture(&Entry { path: p.clone(), dir: true, ..Default::default() }, r, 1.0, 0.0),
        }
    }

    pub fn address(&mut self) {
        let (c, mut a) = (self.st.pal, self.p.area().inset(8.0, 8.0));
        let t = self.st.tab();
        for (glyph, on, act) in [(g::BACK, !t.back.is_empty(), Act::Back), (g::FORWARD, !t.forward.is_empty(), Act::Forward), (g::UP, t.place.parent().is_some(), Act::Up)] {
            let r = a.cut_left(36.0);
            self.button(glyph, r, 15.0, on, act);
        }
        let again = a.cut_right(36.0);
        self.button(g::REFRESH, again, 14.0, true, Act::Refresh);
        a.cut_left(8.0);
        self.p.fill(rect(a.x, a.y + 8.0, 1.0, a.h - 16.0), 0.0, c.line);
        a.cut_left(9.0);
        // Behind everything else: an empty place in the line, to type in.
        self.spot(a, 10.0, Act::Edit(Field::Address));
        if let Some((Field::Address, b)) = &self.st.edit {
            self.p.fill(a, 12.0, c.well);
            self.typing(b, a.inset(12.0, 0.0), 14.0, "Type a path");
            return;
        }
        // The name matters more where there is little room.
        if a.w > 130.0 {
            let icon = a.cut_left(32.0);
            self.place_icon(&t.place, rect(icon.x + 6.0, icon.cy() - 9.0, 18.0, 18.0));
        }
        let crumbs = t.place.crumbs();
        let last = crumbs.len() - 1;
        let wide: Vec<f32> = (0..=last).map(|i| self.p.measure(&crumbs[i].title(), 14.0, if i == last { 600 } else { 400 }) + 16.0 + if i < last { 16.0 } else { 0.0 }).collect();
        // The end of the way matters most.
        let (mut first, mut used) = (last, wide[last]);
        while first > 0 && used + wide[first - 1] + 24.0 <= a.w {
            first -= 1;
            used += wide[first];
        }
        if first > 0 {
            let r = a.cut_left(24.0);
            self.center("…", r, 14.0, 400, c.dim);
            self.spot(r, 8.0, Act::Go(crumbs[first - 1].clone()));
        }
        for i in first..=last {
            let mut r = a.cut_left(wide[i].min(a.w));
            if i < last {
                let arrow = r.cut_right(16.0);
                self.p.icon(g::RIGHT, arrow, 9.0, c.faint);
            }
            let (weight, col) = if i == last { (600, c.text) } else { (400, c.dim) };
            self.text(&crumbs[i].title(), rect(r.x + 8.0, r.y, r.w - 8.0, r.h), 14.0, weight, col);
            self.spot(r.inset(0.0, 3.0), 8.0, if i == last { Act::Edit(Field::Address) } else { Act::Go(crumbs[i].clone()) });
        }
    }

    pub fn search(&mut self) {
        let (c, a) = (self.st.pal, self.p.area().inset(8.0, 8.0));
        self.p.fill(a, 18.0, c.well);
        self.spot(a, 18.0, Act::Edit(Field::Search));
        self.p.icon(g::SEARCH, rect(a.x + 6.0, a.y, 28.0, a.h), 14.0, c.dim);
        let mut r = rect(a.x + 38.0, a.y, a.w - 46.0, a.h);
        let t = self.st.tab();
        if !t.query.is_empty() {
            let x = r.cut_right(26.0);
            self.p.icon(g::CLOSE, x, 10.0, c.dim);
            self.spot(rect(x.x, x.cy() - 13.0, 26.0, 26.0), 13.0, Act::ClearSearch);
        }
        let hint = format!("{} {}", if t.place.note().is_some() { "Find in" } else { "Filter" }, t.place.title());
        match &self.st.edit {
            Some((Field::Search, b)) => self.typing(b, r, 14.0, &hint),
            _ if t.query.is_empty() => {
                if r.w > 130.0 {
                    let key = r.cut_right(48.0);
                    let k = rect(key.x, key.cy() - 11.0, 46.0, 22.0);
                    self.p.fill(k, 6.0, c.track);
                    self.center("Ctrl F", k, 11.0, 400, c.dim);
                    r.w -= 6.0;
                }
                self.text(&hint, r, 14.0, 400, c.faint);
            }
            _ => self.text(&t.query, r, 14.0, 400, c.text),
        }
    }

    pub fn buttons(&mut self) {
        let max = if self.st.maximised { g::RESTORE } else { g::MAX };
        let cells = self.p.area().inset(8.0, 8.0).columns(3, 2.0);
        for ((glyph, act), r) in [(g::MIN, Act::Minimise), (max, Act::Maximise), (g::SHUT, Act::Quit)].into_iter().zip(cells) {
            self.p.icon(glyph, r, 10.5, self.st.pal.text);
            self.spot(r, 18.0, act);
        }
    }

    /// Returns how high everything is.
    pub fn side(&mut self) -> f32 {
        let (c, all) = (self.st.pal, self.p.area());
        let mut a = rect(10.0, 10.0 - self.st.side_scroll, all.w - 20.0, 1e4);
        let top = a.y;
        let here = self.st.tab().place.clone();
        for (glyph, p) in [(g::HOME, Place::Home), (g::PICTURE, Place::Gallery)] {
            let r = a.cut_top(36.0);
            self.row(r, &here, &p);
            self.p.icon(glyph, rect(r.x + 10.0, r.y, 20.0, r.h), 16.0, c.text);
            self.text(&p.title(), rect(r.x + 42.0, r.y, r.w - 48.0, r.h), 13.5, 400, c.text);
        }
        let label = |b: &Self, a: &mut Rect, s: &str| {
            a.cut_top(10.0);
            let r = a.cut_top(26.0);
            b.text(s, rect(r.x + 10.0, r.y, r.w, r.h), 12.0, 600, c.faint);
        };
        label(self, &mut a, "Pinned");
        for e in &self.st.known {
            let r = a.cut_top(36.0);
            self.row(r, &here, &Place::Folder(e.path.clone()));
            self.picture(e, rect(r.x + 10.0, r.cy() - 10.0, 20.0, 20.0), 1.0, 0.0);
            self.text(&e.name, rect(r.x + 42.0, r.y, r.w - 48.0, r.h), 13.5, 400, c.text);
        }
        label(self, &mut a, "Drives");
        let r = a.cut_top(36.0);
        self.row(r, &here, &Place::Computer);
        self.p.icon(g::COMPUTER, rect(r.x + 10.0, r.y, 20.0, r.h), 16.0, c.text);
        self.text("This PC", rect(r.x + 42.0, r.y, r.w - 48.0, r.h), 13.5, 400, c.text);
        for d in &self.st.drives {
            let r = a.cut_top(52.0);
            self.row(r, &here, &Place::Folder(d.path.clone()));
            self.picture(d, rect(r.x + 8.0, r.cy() - 12.0, 24.0, 24.0), 1.0, 0.0);
            let (free, total) = d.space.unwrap_or((0, 1));
            let t = rect(r.x + 42.0, r.y + 8.0, r.w - 84.0, 18.0);
            self.text(&d.name, t, 13.5, 400, c.text);
            self.text(&format!("{} free", bytes(free)), t.offset(0.0, 18.0), 11.5, 400, c.dim);
            let full = 1.0 - free as f32 / total.max(1) as f32;
            self.p.ring(r.right() - 24.0, r.cy(), 10.5, 3.5, full, if full > 0.92 { c.bad } else { c.accent }, c.track);
        }
        a.y - top + 20.0
    }
    fn row(&mut self, r: Rect, here: &Place, p: &Place) {
        if here == p {
            self.p.fill(r.inset(0.0, 1.0), 12.0, self.st.pal.accent.alpha(0.24));
        }
        self.spot(r.inset(0.0, 1.0), 12.0, Act::Go(p.clone()));
    }

    pub fn head(&mut self) {
        let (c, st) = (self.st.pal, self.st);
        let t = st.tab();
        if t.place.note().is_some() {
            return self.note_head();
        }
        let mut a = rect(20.0, 0.0, self.p.size.0 - 32.0, 56.0);
        // Icons or a list.
        let both = a.cut_right(84.0).center(84.0, 34.0);
        self.p.fill(both, 12.0, c.well);
        for ((glyph, grid), r) in [(g::GRID, true), (g::LIST, false)].into_iter().zip(both.inset(2.0, 2.0).columns(2, 0.0)) {
            let on = st.kept.grid == grid;
            if on {
                self.p.fill(r, 10.0, c.accent);
            }
            self.p.icon(glyph, r, 15.0, if on { c.on_accent } else { c.dim });
            self.spot(r, 10.0, Act::Grid(grid));
        }
        a.cut_right(8.0);
        let pane = a.cut_right(36.0).center(36.0, 34.0);
        self.p.icon(g::PANE, pane, 15.0, if st.kept.details { c.accent } else { c.dim });
        self.spot(pane, 10.0, Act::Details);
        if matches!(t.place, Place::Folder(_)) {
            let r = a.cut_right(84.0).center(80.0, 34.0);
            self.p.icon(g::SORT, rect(r.x + 6.0, r.y, 20.0, r.h), 14.0, c.dim);
            self.text("Sort", rect(r.x + 32.0, r.y, 32.0, r.h), 13.5, 400, c.text);
            self.p.icon(g::DOWN, rect(r.x + 60.0, r.y, 16.0, r.h), 8.0, c.dim);
            self.spot(r, 10.0, Act::SortMenu);
        }
        if matches!(t.place, Place::Folder(_)) {
            let r = a.cut_right(40.0).center(36.0, 34.0);
            self.button(g::NEW_FOLDER, r, 15.0, true, Act::NewFolder);
        }
        let title = t.place.title();
        let w = self.p.measure(&title, 18.0, 600).min(a.w - 70.0).max(0.0) + 1.0;
        self.text(&title, a.cut_left(w), 18.0, 600, c.text);
        a.cut_left(12.0);
        if !t.loading {
            let n = t.shown.len();
            self.text(&count(n, "item", "items"), rect(a.x, a.y + 2.0, a.w, a.h), 12.5, 400, c.faint);
        }
        if !st.kept.grid {
            let sorted = matches!(t.place, Place::Folder(_));
            let cols = Columns::new(rect(10.0, 56.0, self.p.size.0 - 20.0, 26.0));
            for (s, r, name) in [(Sort::Name, Some(cols.name), "Name"), (Sort::Date, cols.date, "Date modified"), (Sort::Kind, cols.kind, "Type"), (Sort::Size, cols.size, "Size")] {
                let Some(r) = r else { continue };
                let on = sorted && st.kept.sort == s;
                let w = self.p.measure(name, 12.0, if on { 600 } else { 400 });
                // Above numbers, which end on the right.
                let r = if s == Sort::Size { rect(r.right() - 12.0 - w, r.y, w + 12.0, r.h) } else { r };
                self.text(name, rect(r.x, r.y, r.w + 1.0, r.h), 12.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
                if on {
                    self.p.icon(if st.kept.down { g::DOWN } else { g::RISE }, rect(r.x + w + 5.0, r.y, 12.0, r.h), 8.0, c.dim);
                }
                if sorted {
                    self.spot(rect(r.x - 8.0, r.y, r.w, r.h), 8.0, Act::Sort(s));
                }
            }
            self.p.fill(rect(16.0, 83.0, self.p.size.0 - 32.0, 1.0), 0.0, c.line);
        }
    }

    /// The items between two heights. The painter's origin is at `top`.
    pub fn items(&mut self, grid: &Grid, top: f32, bottom: f32) {
        let st = self.st;
        let t = st.tab();
        for i in grid.rows(top, bottom) {
            let Some(e) = t.item(i) else { continue };
            let r = grid.item(i).offset(0.0, -top);
            let on = t.sel.contains(&i);
            let focus = t.focus == Some(i) && !on;
            if st.kept.grid {
                self.tile(e, r, on, focus);
            } else {
                self.line(e, r, on, focus);
            }
        }
    }
    fn chosen(&self, r: Rect, radius: f32, on: bool, focus: bool) {
        let c = self.st.pal;
        if on {
            self.p.fill(r, radius, c.accent.alpha(if c.dark { 0.17 } else { 0.12 }));
            self.p.stroke(r, radius, 2.0, c.accent);
        } else if focus {
            self.p.stroke(r, radius, 1.0, c.faint);
        }
    }
    fn tile(&self, e: &Entry, r: Rect, on: bool, focus: bool) {
        let c = self.st.pal;
        let (icon, pale) = (self.st.kept.icon, if e.hidden || self.st.cut.contains(&e.path) { 0.5 } else { 1.0 });
        let r = r.inset(4.0, 3.0);
        self.chosen(r, 14.0, on, focus);
        let wide = (r.w - 16.0).min(icon * 1.4);
        self.picture(e, rect(r.cx() - wide / 2.0, r.y + 9.0, wide, icon), pale, 8.0);
        let text = rect(r.x + 6.0, r.y + icon + 13.0, r.w - 12.0, 17.0);
        let col = c.text.alpha(c.text.a * pale);
        let (first, rest) = two_lines(&e.name, |s| self.p.measure(s, 12.5, 400) <= text.w);
        self.center(&first, text, 12.5, 400, col);
        self.center(&rest, text.offset(0.0, 16.0), 12.5, 400, col);
        if on {
            let (x, y) = (r.right() - 14.0, r.y + 14.0);
            self.p.circle(x, y, 9.0, c.accent);
            self.p.icon(g::CHECK, rect(x - 9.0, y - 9.0, 18.0, 18.0), 10.0, c.on_accent);
        }
    }
    fn line(&self, e: &Entry, r: Rect, on: bool, focus: bool) {
        let (c, pale) = (self.st.pal, if e.hidden || self.st.cut.contains(&e.path) { 0.5 } else { 1.0 });
        self.chosen(r.inset(0.0, 1.0), 10.0, on, focus);
        let cols = Columns::new(r);
        self.picture(e, rect(r.x + 10.0, r.cy() - 10.0, 20.0, 20.0), pale, 3.0);
        self.text(&e.name, rect(cols.name.x, r.y, cols.name.w - 10.0, r.h), 13.0, 400, c.text.alpha(c.text.a * pale));
        if let Some(d) = cols.date {
            self.text(&when(e.modified, self.st.clock, self.st.h24), rect(d.x, r.y, d.w - 8.0, r.h), 12.5, 400, c.dim);
        }
        if let Some(d) = cols.kind {
            self.text(&e.kind, rect(d.x, r.y, d.w - 8.0, r.h), 12.5, 400, c.dim);
        }
        if let Some(d) = cols.size {
            let s = match e.space {
                Some((free, _)) => format!("{} free", bytes(free)),
                None if e.dir => String::new(),
                None => bytes(e.size),
            };
            self.right(&s, rect(d.x - 20.0, r.y, d.w + 8.0, r.h), 12.5, c.dim);
        }
    }

    /// Instead of files, when there are none.
    pub fn nothing(&mut self) {
        let (c, a, t) = (self.st.pal, self.p.area(), self.st.tab());
        let (glyph, say) = match &t.error {
            _ if t.loading => return,
            Some(e) => (g::INFO, e.clone()),
            None if !t.query.is_empty() => (g::SEARCH, format!("Nothing here matches \"{}\".", t.query)),
            None => (g::FOLDER, "This folder is empty.".into()),
        };
        self.p.icon(glyph, rect(a.x, a.cy() - 60.0, a.w, 50.0), 34.0, c.faint);
        self.center(&say, rect(a.x + 20.0, a.cy(), a.w - 40.0, 24.0), 14.0, 400, c.dim);
    }

    pub fn details(&mut self) {
        let (c, st, t) = (self.st.pal, self.st, self.st.tab());
        let mut a = self.p.area().inset(18.0, 0.0);
        if let Some((p, path)) = st.page().zip(t.place.note()) {
            return self.note_details(p, path, a);
        }
        let head = a.cut_top(56.0);
        self.text("Details", head, 16.0, 600, c.text);
        let chosen = t.selected();
        let here = Entry { name: t.place.title(), path: t.place.folder().map(PathBuf::from).unwrap_or_default(), dir: true, kind: "File folder".into(), ..Default::default() };
        let show = a.cut_top((a.h * 0.42).min(210.0));
        a.cut_top(14.0);
        let (title, sub, facts): (String, String, Vec<(&str, String)>) = match chosen[..] {
            [] => {
                match t.place {
                    Place::Folder(_) => self.picture(&here, show.center(96.0, 96.0), 1.0, 0.0),
                    _ => self.place_icon(&t.place, show),
                }
                let files = t.shown.iter().filter(|&&i| !t.all[i].dir);
                let (n, size) = files.fold((0, 0), |(n, s), &i| (n + 1, s + t.all[i].size));
                let mut f = vec![];
                if matches!(t.place, Place::Folder(_)) && !t.loading {
                    f = vec![("Folders", (t.shown.len() - n).to_string()), ("Files", n.to_string()), ("Size of files", bytes(size))];
                }
                (here.name.clone(), if t.place.folder().is_some() { here.kind.clone() } else { count(t.shown.len(), "item", "items") }, f)
            }
            [e] => {
                self.picture(e, if e.pictured() { show } else { show.center(112.0, 112.0) }, 1.0, 12.0);
                let mut f = vec![];
                if let Some((free, total)) = e.space {
                    f.extend([("Free", bytes(free)), ("Total", bytes(total))]);
                }
                if !e.dir {
                    f.push(("Size", bytes(e.size)));
                }
                if e.modified > 0 {
                    f.push(("Modified", when(e.modified, st.clock, st.h24)));
                }
                if let Some(p) = e.path.parent() {
                    f.push(("Location", Place::Folder(p.into()).title()));
                }
                (e.name.clone(), e.kind.clone(), f)
            }
            _ => {
                let w = show.w * 0.62;
                for (n, e) in chosen.iter().take(3).enumerate().rev() {
                    let step = n as f32 * 22.0;
                    let r = rect(show.x + 8.0 + step * 1.6, show.bottom() - 100.0 - 14.0 - step, w, 100.0);
                    self.picture(e, r, 1.0 - n as f32 * 0.25, 10.0);
                }
                let size: u64 = chosen.iter().map(|e| e.size).sum();
                let folders = chosen.iter().filter(|e| e.dir).count();
                let mut f = vec![];
                if folders > 0 {
                    f.push(("Folders", folders.to_string()));
                }
                if folders < chosen.len() {
                    f.extend([("Files", (chosen.len() - folders).to_string()), ("Size of files", bytes(size))]);
                }
                (format!("{} selected", chosen.len()), String::new(), f)
            }
        };
        let high = self.p.height(&title, 17.0, 600, a.w).min(68.0);
        let r = a.cut_top(high);
        self.p.text(&title, r, TextStyle { wrap: true, ..style(17.0, 600, c.text, Align::Left) });
        if !sub.is_empty() {
            let r = a.cut_top(24.0);
            self.text(&sub, r, 13.0, 400, c.dim);
        }
        a.cut_top(10.0);
        let r = a.cut_top(1.0);
        self.p.fill(r, 0.0, c.line);
        a.cut_top(8.0);
        for (k, v) in facts {
            if a.h < 28.0 {
                break;
            }
            let mut r = a.cut_top(28.0);
            let l = r.cut_left(100.0);
            self.text(k, l, 13.0, 400, c.dim);
            self.text(&v, r, 13.0, 400, c.text);
        }
        if chosen.len() > 1 {
            a.cut_top(8.0);
            for e in &chosen {
                if a.h < 52.0 {
                    break;
                }
                let r = a.cut_top(38.0);
                self.picture(e, rect(r.x, r.cy() - 14.0, 36.0, 28.0), 1.0, 5.0);
                self.text(&e.name, rect(r.x + 48.0, r.y, r.w - 48.0, r.h), 13.0, 400, c.text);
            }
        }
    }

    pub fn pill(&mut self, words: bool) {
        let c = self.st.pal;
        let mut a = self.p.area().inset(8.0, 7.0);
        a.cut_left(10.0);
        let say = chosen_words(self.st);
        let r = a.cut_left(self.p.measure(&say, 13.0, 600) + 12.0);
        self.text(&say, r, 13.0, 600, c.text);
        self.p.fill(rect(a.x, a.y + 8.0, 1.0, a.h - 16.0), 0.0, c.line);
        a.cut_left(8.0);
        for (glyph, label, act) in pill_acts(self.st) {
            let w = if words { self.p.measure(label, 13.0, 400) + 44.0 } else { 40.0 };
            let r = a.cut_left(w);
            self.p.icon(glyph, rect(r.x + 8.0, r.y, 24.0, r.h), 15.0, c.text);
            if words {
                self.text(label, rect(r.x + 36.0, r.y, r.w - 38.0, r.h), 13.0, 400, c.text);
            }
            self.spot(r, 17.0, act);
        }
        if self.st.page().is_none() {
            let r = a.cut_left(36.0);
            self.p.icon(g::CLOSE, r, 11.0, c.dim);
            self.spot(r, 17.0, Act::Deselect);
        }
    }

    pub fn note(&mut self) {
        let c = self.st.pal;
        let Some((text, undo)) = &self.st.note else { return };
        let mut a = self.p.area().inset(6.0, 6.0);
        a.cut_left(14.0);
        if *undo {
            let r = a.cut_right(NOTE_UNDO);
            self.p.fill(r, 16.0, c.raised);
            self.p.icon(g::UNDO, rect(r.x + 10.0, r.y, 20.0, r.h), 13.0, c.text);
            self.text("Undo", rect(r.x + 36.0, r.y, r.w - 36.0, r.h), 13.0, 600, c.text);
            self.spot(r, 16.0, Act::Undo);
        }
        self.text(text, a, 13.0, 400, c.text);
    }
    pub fn name(&mut self) {
        let Some((Field::Name, b)) = &self.st.edit else { return };
        let a = self.p.area();
        self.spot(a, 0.0, Act::Edit(Field::Name));
        self.p.stroke(a.inset(1.0, 1.0), 11.0, 1.5, self.st.pal.accent);
        self.typing(b, a.inset(12.0, 0.0), 14.0, "Name");
    }

    fn note_head(&mut self) {
        let (c, st) = (self.st.pal, self.st);
        let mut a = rect(20.0, 0.0, self.p.size.0 - 32.0, 56.0);
        if let Some(p) = st.page() {
            let both = a.cut_right(132.0).center(132.0, 34.0);
            self.p.fill(both, 12.0, c.well);
            for ((name, read), r) in [("Edit", false), ("Read", true)].into_iter().zip(both.inset(2.0, 2.0).columns(2, 0.0)) {
                let on = p.read == read;
                if on {
                    self.p.fill(r, 10.0, c.accent);
                }
                self.center(name, r, 13.0, if on { 600 } else { 400 }, if on { c.on_accent } else { c.dim });
                self.spot(r, 10.0, Act::Read(read));
            }
            a.cut_right(8.0);
        }
        let pane = a.cut_right(36.0).center(36.0, 34.0);
        self.p.icon(g::PANE, pane, 15.0, if st.kept.details { c.accent } else { c.dim });
        self.spot(pane, 10.0, Act::Details);
        let new = a.cut_right(40.0).center(36.0, 34.0);
        self.button(g::ADD, new, 14.0, true, Act::NewNote);
        let title = st.tab().place.title();
        let w = self.p.measure(&title, 18.0, 600).min(a.w - 70.0).max(0.0) + 1.0;
        let r = a.cut_left(w);
        self.text(&title, r, 18.0, 600, c.text);
        self.spot(rect(r.x - 8.0, 11.0, r.w + 16.0, 34.0), 10.0, Act::Rename);
        a.cut_left(14.0);
        if let Some(p) = st.page() {
            let say = if p.stuck {
                "Not saved"
            } else if p.note.changed() {
                "Writing"
            } else {
                "Saved"
            };
            self.text(say, rect(a.x, a.y + 2.0, a.w, a.h), 12.5, 400, if p.stuck { c.bad } else { c.faint });
        }
    }
    /// What lies between two heights of a note. The painter's origin is at `top`.
    pub fn page(&mut self, top: f32, bottom: f32) {
        let (c, st) = (self.st.pal, self.st);
        let Some(p) = st.page() else { return };
        let here = st.tab().place.note().unwrap_or(Path::new(""));
        let (from, to) = p.note.selection();
        let caret = p.note.caret.line;
        let seen = p.between(top, bottom);
        for i in seen.clone() {
            let b = &p.blocks[i];
            let (x, y) = (p.x + b.left, b.y + b.top - top);
            if b.code() && (i == seen.start || !p.blocks[i - 1].code()) {
                // One box behind all of it, also behind what is painted elsewhere.
                let first = (0..=i).rev().take_while(|n| p.blocks[*n].code()).last().unwrap_or(i);
                let last = (i..p.blocks.len()).take_while(|n| p.blocks[*n].code()).last().unwrap_or(i);
                let (f, l) = (&p.blocks[first], &p.blocks[last]);
                self.p.fill(rect(p.x, f.y + f.top - top, p.w, l.y + l.h - f.y - f.top), 10.0, c.well);
            }
            if from != to && (from.line..=to.line).contains(&i) {
                let (a, z) = (if i == from.line { from.col } else { 0 }, if i == to.line { to.col } else { p.note.len(i) });
                let mut boxes = p.boxes(i, a, z);
                if i < to.line {
                    // The end of the line is selected too.
                    let (ex, ey, eh) = p.spot(pos(i, p.note.len(i)));
                    boxes.push(rect(ex, ey, 6.0, eh));
                }
                for r in boxes {
                    self.p.fill(r.offset(p.x, -top), 3.0, c.accent.alpha(0.35));
                }
            }
            let mut n = 0;
            for (k, l) in b.looks.iter().zip(b.text.lengths()) {
                let col = match k.bits {
                    x if x & md::SIGN != 0 => None,
                    x if x & md::CODE != 0 && !b.code() => Some(c.track),
                    x if x & md::MARK != 0 => Some(c.accent.alpha(0.3)),
                    x if x & md::TAG != 0 => Some(c.accent.alpha(0.16)),
                    _ => None,
                };
                if let Some(col) = col {
                    for r in b.text.boxes(n, n + l) {
                        self.p.fill(r.offset(x, y).inset(-2.0, 2.5), 5.0, col);
                    }
                }
                n += l;
            }
            let mark = b.mark().offset(p.x, -top);
            match (&b.lead, b.kind) {
                (Some(_), Kind::Quote) => self.p.fill(rect(p.x + 2.0, y, 3.0, b.h - b.top), 1.5, c.accent),
                (Some(_), Kind::Bullet) => self.p.circle(mark.cx() + 2.0, mark.cy() + 0.5, 2.6, c.dim),
                (Some(s), Kind::Number) => self.right(s.trim(), rect(mark.x - 20.0, y, 38.0, 25.0), 14.0, c.dim),
                (Some(_), Kind::Task(done)) => {
                    if done {
                        self.p.fill(mark, 5.0, c.accent);
                        self.p.icon(g::CHECK, mark, 11.0, c.on_accent);
                    } else {
                        self.p.stroke(mark.inset(0.75, 0.75), 4.5, 1.5, c.dim);
                    }
                }
                _ => {}
            }
            if b.kind == Kind::Rule && (p.read || i != caret) {
                self.p.fill(rect(p.x, y + 12.0, p.w, 1.0), 0.0, c.line);
            }
            if let Some(f) = &b.picture {
                let modified = std::fs::metadata(f).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
                let e = Entry { name: f.file_name().unwrap_or_default().to_string_lossy().into_owned(), path: f.clone(), modified, ..Default::default() };
                self.picture(&e, rect(p.x, y + 4.0, p.w, b.h - b.top - 12.0), 1.0, 10.0);
                continue;
            }
            let done = b.kind == Kind::Task(true);
            self.p.rich(&b.text, x, y, |n| {
                let k = b.looks[n];
                match k.bits {
                    x if x & md::SIGN != 0 => c.faint,
                    _ if k.link > 0 => match &b.links[k.link as usize - 1] {
                        // Nobody has written that one yet.
                        Link::Note(to) if st.vault.find(to, here).is_none() => c.accent.alpha(0.6),
                        _ => c.accent,
                    },
                    x if x & md::TAG != 0 => c.accent,
                    _ if done || b.kind == Kind::Quote || b.kind == Kind::Fence => c.dim,
                    _ => c.text,
                }
            });
        }
        if p.note.lines.len() == 1 && p.note.lines[0].is_empty() && top == 0.0 {
            self.text(if p.read { "Nothing is written here yet." } else { "Write something" }, rect(p.x, 12.0, p.w, 25.0), 15.0, 400, c.faint);
        }
    }
    fn note_details(&mut self, p: &Page, path: &Path, mut a: Rect) {
        let c = self.st.pal;
        let head = a.cut_top(56.0);
        self.text("Linked from", head, 16.0, 600, c.text);
        let back = self.st.vault.back(path);
        if back.is_empty() {
            let r = a.cut_top(24.0);
            self.text("No other note links here yet.", r, 13.0, 400, c.faint);
        }
        let all = back.len();
        // Some room stays for the headings.
        let room = ((a.h * 0.6 / 52.0) as usize).max(1);
        for (from, line) in back.into_iter().take(room) {
            let r = a.cut_top(52.0);
            self.spot(rect(r.x - 10.0, r.y, r.w + 20.0, 48.0), 10.0, Act::Go(Place::Note(from.clone())));
            self.p.icon(g::NOTE, rect(r.x, r.y + 5.0, 18.0, 18.0), 14.0, c.dim);
            self.text(&vault::name(&from), rect(r.x + 28.0, r.y + 5.0, r.w - 28.0, 18.0), 13.5, 600, c.text);
            self.text(&line, rect(r.x + 28.0, r.y + 24.0, r.w - 28.0, 18.0), 12.0, 400, c.dim);
        }
        if all > room {
            let r = a.cut_top(24.0);
            self.text(&format!("and {} more", all - room), rect(r.x + 28.0, r.y, r.w - 28.0, r.h), 12.0, 400, c.faint);
        }
        if p.outline.is_empty() {
            return;
        }
        a.cut_top(12.0);
        let r = a.cut_top(1.0);
        self.p.fill(r, 0.0, c.line);
        let r = a.cut_top(46.0);
        self.text("On this page", r, 16.0, 600, c.text);
        let least = p.outline.iter().map(|o| o.0).min().unwrap_or(1);
        for (deep, text, line) in &p.outline {
            if a.h < 40.0 {
                break;
            }
            let r = a.cut_top(30.0);
            self.spot(rect(r.x - 10.0, r.y, r.w + 20.0, r.h), 9.0, Act::Line(*line));
            let by = (deep - least) as f32 * 14.0;
            self.text(text, rect(r.x + by, r.y, r.w - by, r.h), 13.0, 400, if *deep == least { c.text } else { c.dim });
        }
    }

    pub fn menu(&mut self, items: &[Item]) {
        let c = self.st.pal;
        let mut a = self.p.area().inset(6.0, 6.0);
        for i in items {
            let Some(act) = &i.act else {
                let r = a.cut_top(LINE);
                self.p.fill(rect(r.x + 8.0, r.cy(), r.w - 16.0, 1.0), 0.0, c.line);
                continue;
            };
            let r = a.cut_top(ROW);
            self.p.icon(i.glyph, rect(r.x + 8.0, r.y, 22.0, r.h), 14.0, c.text);
            self.text(&i.label, rect(r.x + 40.0, r.y, r.w - 44.0, r.h), 13.0, 400, c.text);
            self.right(i.hint, rect(r.x, r.y, r.w - 12.0, r.h), 11.5, c.faint);
            self.spot(r, 9.0, act.clone());
        }
    }
}

pub const PILL_HEIGHT: f32 = 48.0;
pub const NOTE_HEIGHT: f32 = 44.0;
const NOTE_UNDO: f32 = 84.0;
pub fn note_width(note: &(String, bool), measure: impl Fn(&str, f32, u16) -> f32) -> f32 {
    measure(&note.0, 13.0, 400) + 40.0 + if note.1 { NOTE_UNDO + 8.0 } else { 0.0 }
}

/// What can be done to everything that is selected.
fn pill_acts(st: &State) -> Vec<(char, &'static str, Act)> {
    if st.page().is_some() {
        return vec![
            (g::BOLD, "Bold", Act::Around("**")),
            (g::ITALIC, "Italic", Act::Around("*")),
            (g::CODE, "Code", Act::Around("`")),
            (g::LINK, "Link", Act::NoteLink),
            (g::TASK, "Task", Act::Task),
        ];
    }
    let sel = st.tab().selected();
    let mut v = vec![(g::OPEN, "Open", Act::Open), (g::COPY, "Copy", Act::Copy)];
    if sel.iter().all(|e| st.loose(e)) {
        v.push((g::CUT, "Cut", Act::Cut));
        if sel.len() == 1 {
            v.push((g::RENAME, "Rename", Act::Rename));
        }
        v.push((g::DELETE, "Delete", Act::Delete));
    } else {
        v.push((g::LINK, "Copy path", Act::CopyPath));
    }
    v
}

fn chosen_words(st: &State) -> String {
    if let Some(p) = st.page() {
        return count(p.words, "word", "words");
    }
    format!("{} selected", st.tab().sel.len())
}
/// `measure` gives the width of a text by its size and weight.
pub fn pill_width(st: &State, words: bool, measure: impl Fn(&str, f32, u16) -> f32) -> f32 {
    let all: f32 = pill_acts(st).iter().map(|p| if words { measure(p.1, 13.0, 400) + 44.0 } else { 40.0 }).sum();
    16.0 + 10.0 + measure(&chosen_words(st), 13.0, 600) + 12.0 + 8.0 + all + if st.page().is_some() { 0.0 } else { 36.0 }
}

pub struct Item {
    pub glyph: char,
    pub label: String,
    pub hint: &'static str,
    /// `None`: a line between others.
    pub act: Option<Act>,
}
const ROW: f32 = 34.0;
const LINE: f32 = 9.0;

pub fn item(glyph: char, label: &str, hint: &'static str, act: Act) -> Item {
    Item { glyph, label: label.into(), hint, act: Some(act) }
}
pub fn line() -> Item {
    Item { glyph: ' ', label: String::new(), hint: "", act: None }
}
pub fn menu_size(items: &[Item], measure: impl Fn(&str, f32, u16) -> f32) -> (f32, f32) {
    let wide = |i: &Item| measure(&i.label, 13.0, 400) + measure(i.hint, 11.5, 400) + 90.0;
    (items.iter().map(wide).fold(190.0, f32::max), 12.0 + items.iter().map(|i| if i.act.is_some() { ROW } else { LINE }).sum::<f32>())
}

struct Columns {
    name: Rect,
    date: Option<Rect>,
    kind: Option<Rect>,
    size: Option<Rect>,
}
impl Columns {
    fn new(r: Rect) -> Columns {
        let mut a = r;
        a.cut_left(42.0);
        a.cut_right(12.0);
        let size = (r.w > 330.0).then(|| a.cut_right(84.0));
        let kind = (r.w > 620.0).then(|| a.cut_right((r.w * 0.2).min(170.0)));
        let date = (r.w > 460.0).then(|| a.cut_right(146.0));
        Columns { name: a, date, kind, size }
    }
}

/// Break a name where it reads best. What does not fit in the second line is cut there.
fn two_lines(s: &str, fits: impl Fn(&str) -> bool) -> (String, String) {
    if fits(s) {
        return (s.into(), String::new());
    }
    let chars: Vec<char> = s.chars().collect();
    let mut n = 1;
    while n < chars.len() && fits(&chars[..n + 1].iter().collect::<String>()) {
        n += 1;
    }
    let good = (n / 3..n).rev().find(|&i| matches!(chars[i], ' ' | '-' | '_' | '.')).map_or(n, |i| if chars[i] == '.' { i } else { i + 1 });
    let good = good.max(1);
    (chars[..good].iter().collect::<String>().trim_end().into(), chars[good..].iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_names_break_well() {
        let fits = |s: &str| s.chars().count() <= 10;
        assert_eq!(two_lines("short.txt", fits), ("short.txt".into(), "".into()));
        assert_eq!(two_lines("holiday in Rome.png", fits), ("holiday".into(), "in Rome.png".into()));
        assert_eq!(two_lines("abcdefghijklmnop", fits), ("abcdefghij".into(), "klmnop".into()));
        assert_eq!(two_lines("żółwżółwżółw", fits).0.chars().count(), 10);
        assert_eq!(two_lines("ab", |_| false).0, "a");
    }
}

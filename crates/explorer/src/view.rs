//! What the islands look like. Every function paints one and says, in the same pass, what can be clicked.
use crate::code::{Code, Shade};
use crate::disk::{Key, Pictures};
use crate::look;
use crate::md::{self, Kind, Link};
use crate::model::*;
use crate::note::pos;
use crate::page::Page;
use crate::shelf::{Item as Thing, Shelf};
use crate::vault::{self, Vault};
use serde::{Deserialize, Serialize};
use smooth_compose::{Align, Bitmap, Painter, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Explorer, Top};
use smooth_core::edit::TextBox;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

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
    pub const NEW_FILE: char = '\u{E7C3}';
    pub const ZIP: char = '\u{F012}';
    pub const MORE: char = '\u{E7AC}';
    pub const TERMINAL: char = '\u{E756}';
    pub const NEW_FOLDER: char = '\u{E8F4}';
    pub const MIN: char = '\u{E921}';
    pub const MAX: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const SHUT: char = '\u{E8BB}';
    pub const NOTE: char = '\u{E70B}';
    pub const BOLD: char = '\u{E8DD}';
    pub const ITALIC: char = '\u{E8DB}';
    pub const EDIT: char = '\u{E70F}';
    pub const WIDER: char = '\u{E740}';
    pub const TASK: char = '\u{E73A}';
    pub const CODE: char = '\u{E943}';
    pub const PIN: char = '\u{E718}';
    pub const UNPIN: char = '\u{E77A}';
    pub const SPACE: char = '\u{E81E}';
    pub const LESS: char = '\u{E738}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const ENTER: char = '\u{E751}';
    pub const SIDE: char = '\u{E8A0}';
    pub const SETTINGS: char = '\u{E713}';
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Isle {
    /// What the next four lie on, if they are not islands.
    Top,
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
    /// Going to a file by a few letters.
    Jump,
    /// What a button does, after some time over it.
    Tip,
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Address,
    Search,
    Name,
    Jump,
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
    Jump,
    /// To one of those that are offered.
    JumpTo(usize),
    /// Play a film or music, or stop for a while.
    Play,
    Seek,
    Settings,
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
    NewFile,
    /// Into a ZIP file, or out of an archive.
    Zip,
    Unzip,
    OpenWith,
    Terminal,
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
    /// Write the note that is read in the details, or be done with it.
    Beside,
    SelectAll,
    /// To a line of a note.
    Line(usize),
    /// Whether other programs open folders here.
    Default,
    Deselect,
    /// Put something on the side, or take it from there.
    Pin(PathBuf),
    Unpin(PathBuf),
    UsualPins,
    /// Show or hide what is in a workspace.
    Fold(String),
    NewSpace,
    NameSpace(String),
    CloseSpace(String),
    /// Which workspace should this go into?
    SpaceMenu,
    /// What is selected goes into a workspace, or into a new one.
    AddTo(Option<String>),
    /// What is selected leaves the workspace in front. The files stay.
    TakeOut,
    TakeFrom(String, PathBuf),
    /// A file in its folder, or in a workspace.
    Show(PathBuf),
    Kept(String, PathBuf),
    InTab(Place),
    CloseOthers(usize),
    Reopen,
    PropertiesOf(PathBuf),
    Side,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Corner radius of the highlight under the pointer.
    pub glow: f32,
}

/// What a row on the side stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Pins,
    Pin(usize),
    Spaces,
    Space(usize),
    Kept(usize, usize),
    Drive(usize),
}
/// Something held by the mouse among others like it: which one, and where its top or left is now.
#[derive(Clone, Copy, Debug)]
pub struct Lift {
    pub isle: Isle,
    pub n: usize,
    pub at: f32,
}
/// One that made room, and how far it was from where it belongs.
#[derive(Clone, Copy, Debug)]
pub struct Slide {
    pub isle: Isle,
    pub n: usize,
    pub by: f32,
    pub since: Instant,
}
pub const SLIDE: Duration = Duration::from_millis(170);
impl Slide {
    pub fn now(&self) -> f32 {
        let t = (self.since.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.0);
        self.by * (1.0 - t).powi(3)
    }
}
/// Files to choose from by typing a few letters.
pub struct Jump {
    /// The question the files are an answer to.
    pub no: u64,
    pub query: String,
    pub pool: Vec<Entry>,
    pub seen: HashSet<PathBuf>,
    /// The ones offered, and which of them is chosen.
    pub hits: Vec<usize>,
    pub at: usize,
    /// Something came already.
    pub ready: bool,
    /// The folder one is in, and how many at the beginning were used or kept.
    pub here: Option<PathBuf>,
    pub used: usize,
}
pub const JUMP_ROWS: usize = 8;
const JUMP_ROW: f32 = 46.0;
const JUMP_FIELD: f32 = 60.0;
impl Jump {
    pub fn high(&self) -> f32 {
        JUMP_FIELD + self.hits.len().max(1) as f32 * JUMP_ROW + 8.0
    }
}
/// Something that plays, and how far it is, in seconds.
pub struct Film {
    pub path: PathBuf,
    pub on: bool,
    pub at: f32,
    pub long: f32,
}
/// What is inside of a file.
pub enum Body {
    Note(Page),
    Code(Code),
    /// Its first pages, and how many there are.
    Sheets(Vec<Rc<Bitmap>>, u32),
}
/// A file that is read without being opened.
pub struct Peek {
    pub path: PathBuf,
    pub modified: i64,
    /// `None` until it is read.
    pub body: Option<Result<Body, String>>,
    /// Only its beginning is shown.
    pub cut: bool,
    /// The file has changed since.
    pub stale: bool,
    /// Where it begins in its island.
    pub y: f32,
}

/// What is remembered from one time to the next.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub place: String,
    pub grid: bool,
    pub icon: f32,
    pub details: bool,
    pub side: bool,
    /// How wide those are. 0: as the window sees fit.
    pub side_width: f32,
    pub details_width: f32,
    pub hidden: bool,
    pub sort: Sort,
    pub down: bool,
    /// Left, top, right, bottom of the window when it is not maximised.
    pub window: Option<[i32; 4]>,
    pub maximised: bool,
    pub accent: String,
    /// The picture that colour is from, and when it was written.
    pub wall: String,
}
impl Default for Kept {
    fn default() -> Self {
        Kept {
            place: String::new(),
            grid: true,
            icon: 72.0,
            details: true,
            side: true,
            side_width: 0.0,
            details_width: 0.0,
            hidden: false,
            sort: Sort::Name,
            down: false,
            window: None,
            maximised: false,
            accent: "#8b7cff".into(),
            wall: String::new(),
        }
    }
}
impl Kept {
    /// Take over how files are shown, and nothing else.
    pub fn take_view(&mut self, from: &Kept) {
        *self = Kept { place: self.place.clone(), window: self.window, maximised: self.maximised, accent: self.accent.clone(), wall: self.wall.clone(), ..from.clone() };
    }
    pub fn same_view(&self, other: &Kept) -> bool {
        let of = |k: &Kept| (k.grid, k.icon, k.details, k.side, k.side_width, k.details_width, k.hidden, k.sort, k.down);
        of(self) == of(other)
    }
}

/// The pictures there are, and those somebody has been asked to draw.
pub struct Pics {
    have: HashMap<Key, Option<Rc<Bitmap>>>,
    asked: HashSet<Key>,
    /// Bytes of those there are.
    size: usize,
    /// What the painting since the last look had to do without.
    pub missed: Vec<Key>,
    work: Pictures,
}
impl Pics {
    pub fn new(work: Pictures) -> Pics {
        Pics { have: HashMap::new(), asked: HashSet::new(), size: 0, missed: vec![], work }
    }
    fn get(&mut self, e: &Entry, px: u32) -> Option<Rc<Bitmap>> {
        let key = (if e.plain() { format!("*.{}", e.ext()) } else { format!("{}|{}", e.path.display(), e.modified) }, px);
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
        self.size += b.as_ref().map_or(0, |b| b.bgra.len());
        self.have.insert(key, b);
    }
    /// Somewhere else now: what nobody waits for is not drawn, and old pictures go when there are many.
    pub fn moved_on(&mut self) {
        const MANY: usize = 1000;
        const MUCH: usize = 48 << 20;
        for k in self.work.forget() {
            self.asked.remove(&k);
        }
        if self.have.len() > MANY || self.size > MUCH {
            self.have.clear();
            self.size = 0;
        }
    }
}

pub struct State {
    /// Chosen in the settings of Smooth.
    pub prefs: Explorer,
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
    pub shelf: Shelf,
    /// What is pinned until somebody changes it.
    pub usual: Vec<Thing>,
    pub lift: Option<Lift>,
    pub slides: Vec<Slide>,
    pub peek: Option<Peek>,
    /// The note that is written in the details, with the keyboard in it.
    pub beside: Option<PathBuf>,
    pub tip: Option<String>,
    pub jump: Option<Jump>,
    pub film: Option<Film>,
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
    /// The note the keyboard writes into: in the details, or in front.
    pub fn in_hand(&self) -> Option<&Path> {
        self.beside.as_deref().or(self.tab().place.note())
    }
    pub fn paper(&self) -> Option<&Page> {
        self.pages.get(self.in_hand()?)
    }
    pub fn pins(&self) -> &[Thing] {
        self.shelf.pins.as_deref().unwrap_or(&self.usual)
    }
    /// The user's own folders have names of their own.
    pub fn called(&self, p: &Path) -> String {
        self.known.iter().chain(&self.drives).find(|k| crate::ops::same(&k.path, p)).map_or_else(|| folder_name(p), |k| k.name.clone())
    }
    /// How far one of a row is from where it belongs, or where it is held.
    fn aside(&self, isle: Isle, n: usize) -> f32 {
        self.slides.iter().filter(|s| s.isle == isle && s.n == n).map(|s| s.now()).sum()
    }
    fn held(&self, isle: Isle, n: usize) -> Option<f32> {
        self.lift.filter(|l| l.isle == isle && l.n == n).map(|l| l.at)
    }
    /// The held one is painted last, over the others.
    fn order(&self, isle: Isle, len: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (0..len).collect();
        if let Some(l) = self.lift.filter(|l| l.isle == isle && l.n < len) {
            v.remove(l.n);
            v.push(l.n);
        }
        v
    }
    pub fn sides(&self) -> Sides {
        Sides { side: self.kept.side.then_some(self.kept.side_width), details: self.kept.details.then_some(self.kept.details_width) }
    }
    /// Whether a search goes further than what is listed.
    pub fn hunted(&self) -> bool {
        match self.tab().place {
            Place::Gallery | Place::Note(_) => false,
            Place::Home | Place::Computer => true,
            _ => self.prefs.deep_search,
        }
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
            Grid::list(w, n, self.prefs.compact)
        }
    }
    /// Whether something can be moved, renamed and deleted. Drives and the user's own main folders stay.
    pub fn loose(&self, e: &Entry) -> bool {
        e.space.is_none() && !e.gone && self.loose_path(&e.path)
    }
    pub fn loose_path(&self, p: &Path) -> bool {
        p.parent().is_some() && !self.known.iter().map(|k| &k.path).chain(&self.firm).any(|k| crate::ops::same(k, p))
    }
    /// A name as it shows: with its ending, or without.
    fn shown<'e>(&self, e: &'e Entry) -> &'e str {
        match e.name.rsplit_once('.') {
            Some((stem, _)) if !self.prefs.endings && !e.dir && !stem.is_empty() => stem,
            _ => &e.name,
        }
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
    pub rows: Vec<(Rect, Row)>,
    /// Lies behind everything and glides: the tab or the place in front.
    pub mark: Option<(Rect, f32, Color)>,
}

const fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle { size, weight, align, color, wrap: false }
}

impl<'a, 'p> Board<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, st: &'a State) -> Board<'a, 'p> {
        Board { p, st, spots: vec![], caret: None, text_x: 0.0, rows: vec![], mark: None }
    }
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
        // Two spots for every tab, so that their numbers tell which one it is.
        let mut spots = vec![Spot { r: Rect::default(), act: Act::Back, glow: 0.0 }; 2 * n];
        for i in self.st.order(Isle::Tabs, n) {
            let t = &self.st.tabs[i];
            let x = self.st.held(Isle::Tabs, i).unwrap_or(a.x + i as f32 * each + self.st.aside(Isle::Tabs, i));
            let r = rect(x, a.y, each - 4.0, a.h);
            (spots[2 * i].act, spots[2 * i + 1].act) = (Act::Tab(i), Act::Tab(i));
            if r.w < 14.0 {
                continue;
            }
            let on = i == self.st.now;
            if self.st.held(Isle::Tabs, i).is_some() {
                self.lifted(r, 19.0);
            } else if on {
                self.mark = Some((r, 19.0, c.raised));
            }
            spots[2 * i] = Spot { r, act: Act::Tab(i), glow: 19.0 };
            let cross = on && r.w > 62.0 || matches!(self.st.hover, Some((Isle::Tabs, s)) if s / 2 == i) && r.w > 90.0;
            if r.w < 62.0 {
                // No room for words.
                self.place_icon(&t.place, r.center(18.0, 18.0));
                continue;
            }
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
                spots[2 * i + 1] = Spot { r: x, act: Act::CloseTab(i), glow: 12.0 };
            }
        }
        self.spots.extend(spots);
        let plus = rect(a.x + n as f32 * each + 1.0, a.cy() - 17.0, 34.0, 34.0);
        self.button(g::ADD, plus, 13.0, true, Act::NewTab);
    }

    fn place_icon(&self, p: &Place, r: Rect) {
        let (c, size) = (self.st.pal, (r.h * 0.84).min(64.0));
        match p {
            Place::Home => self.p.icon(g::HOME, r, size, c.text),
            Place::Gallery => self.p.icon(g::PICTURE, r, size, c.text),
            Place::Computer => self.p.icon(g::COMPUTER, r, size, c.text),
            Place::Space(_) => self.p.icon(g::SPACE, r, size, c.accent),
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
        if self.st.prefs.top != Top::Islands {
            // Without an island of its own, it shows where it is.
            self.p.fill(a, 12.0, c.well);
        }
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
        let hint = match &t.place {
            Place::Note(_) => format!("Find in {}", t.place.title()),
            Place::Home | Place::Computer => "Search everywhere".into(),
            _ => format!("Search {}", t.place.title()),
        };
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
        let mut a = self.p.area().inset(8.0, 8.0);
        if a.w > 130.0 {
            let r = a.cut_left(34.0);
            self.button(g::SETTINGS, r, 14.0, true, Act::Settings);
            a.cut_left(4.0);
        }
        let cells = a.columns(3, 2.0);
        for ((glyph, act), r) in [(g::MIN, Act::Minimise), (max, Act::Maximise), (g::SHUT, Act::Quit)].into_iter().zip(cells) {
            self.p.icon(glyph, r, 10.5, self.st.pal.text);
            self.spot(r, 18.0, act);
        }
    }

    /// Returns how high everything is.
    pub fn side(&mut self) -> f32 {
        const ROW: f32 = 36.0;
        const SMALL: f32 = 30.0;
        let (c, st, all) = (self.st.pal, self.st, self.p.area());
        let mut a = rect(10.0, 10.0, all.w - 20.0, 1e5);
        for (glyph, p) in [(g::HOME, Place::Home), (g::PICTURE, Place::Gallery)] {
            let r = a.cut_top(ROW);
            self.p.icon(glyph, rect(r.x + 10.0, r.y, 20.0, r.h), 16.0, c.text);
            self.row(r, &p.title(), Act::Go(p));
        }
        let r = a.cut_top(ROW);
        self.p.icon(g::SEARCH, rect(r.x + 10.0, r.y, 20.0, r.h), 15.0, c.text);
        self.right("Ctrl P", rect(r.x, r.y, r.w - 12.0, r.h), 11.5, c.faint);
        self.row(r, "Go to a file", Act::Jump);

        let r = self.label(&mut a, "Pinned");
        self.rows.push((r, Row::Pins));
        let pins = st.pins();
        let first = a.cut_top(ROW * pins.len() as f32);
        for n in st.order(Isle::Side, pins.len()) {
            let i = &pins[n];
            let held = st.held(Isle::Side, n);
            let y = held.unwrap_or(first.y + n as f32 * ROW + st.aside(Isle::Side, n));
            let r = rect(first.x, y, first.w, ROW);
            if held.is_some() {
                self.lifted(r.inset(0.0, 1.0), 12.0);
            }
            self.rows.push((r, Row::Pin(n)));
            self.picture(&Entry { path: i.path.clone(), dir: i.dir, ..Default::default() }, rect(r.x + 10.0, r.cy() - 10.0, 20.0, 20.0), 1.0, 0.0);
            self.row(r, &st.called(&i.path), if i.dir { Act::Go(Place::Folder(i.path.clone())) } else { Act::Show(i.path.clone()) });
        }
        if pins.is_empty() {
            let r = a.cut_top(ROW);
            self.text("Drag folders here", rect(r.x + 10.0, r.y, r.w, r.h), 12.5, 400, c.faint);
            self.rows.push((r, Row::Pins));
        }

        let r = self.label(&mut a, "Workspaces");
        self.rows.push((r, Row::Spaces));
        self.button(g::ADD, rect(r.right() - 30.0, r.cy() - 13.0, 26.0, 26.0), 11.0, true, Act::NewSpace);
        for (n, s) in st.shelf.spaces.iter().enumerate() {
            let r = a.cut_top(ROW);
            self.rows.push((r, Row::Space(n)));
            self.p.icon(g::SPACE, rect(r.x + 10.0, r.y, 20.0, r.h), 16.0, c.accent);
            self.row(r, &s.name, Act::Go(Place::Space(s.name.clone())));
            if s.items.is_empty() {
                continue;
            }
            let fold = rect(r.right() - 32.0, r.cy() - 13.0, 26.0, 26.0);
            self.p.icon(if s.open { g::DOWN } else { g::RIGHT }, fold, 9.0, c.dim);
            self.spot(fold, 9.0, Act::Fold(s.name.clone()));
            if !s.open {
                continue;
            }
            const MOST: usize = 14;
            for (m, i) in s.items.iter().enumerate().take(MOST) {
                let r = a.cut_top(SMALL);
                let r = rect(r.x + 18.0, r.y, r.w - 18.0, r.h);
                self.rows.push((r, Row::Kept(n, m)));
                self.picture(&Entry { path: i.path.clone(), dir: i.dir, ..Default::default() }, rect(r.x + 10.0, r.cy() - 8.0, 16.0, 16.0), 1.0, 0.0);
                self.row(r, &st.called(&i.path), if i.dir { Act::Go(Place::Folder(i.path.clone())) } else { Act::Kept(s.name.clone(), i.path.clone()) });
            }
            if s.items.len() > MOST {
                let r = a.cut_top(SMALL);
                let r = rect(r.x + 18.0, r.y, r.w - 18.0, r.h);
                self.row(r, &format!("{} more", s.items.len() - MOST), Act::Go(Place::Space(s.name.clone())));
            }
        }
        if st.shelf.spaces.is_empty() {
            let r = a.cut_top(56.0);
            let r = r.inset(1.0, 1.0);
            self.rows.push((r, Row::Spaces));
            self.p.stroke(r, 12.0, 1.0, c.line);
            self.center("Drag files and folders here", rect(r.x + 6.0, r.y + 9.0, r.w - 12.0, 18.0), 12.0, 400, c.dim);
            self.center("to keep them together", rect(r.x + 6.0, r.y + 26.0, r.w - 12.0, 18.0), 12.0, 400, c.faint);
            self.spot(r, 12.0, Act::NewSpace);
        }

        self.label(&mut a, "Drives");
        let r = a.cut_top(ROW);
        self.p.icon(g::COMPUTER, rect(r.x + 10.0, r.y, 20.0, r.h), 16.0, c.text);
        self.row(r, "This PC", Act::Go(Place::Computer));
        for (n, d) in st.drives.iter().enumerate() {
            let r = a.cut_top(52.0);
            self.rows.push((r, Row::Drive(n)));
            self.row(r, "", Act::Go(Place::Folder(d.path.clone())));
            self.picture(d, rect(r.x + 8.0, r.cy() - 12.0, 24.0, 24.0), 1.0, 0.0);
            let (free, total) = d.space.unwrap_or((0, 1));
            let t = rect(r.x + 42.0, r.y + 8.0, r.w - 84.0, 18.0);
            self.text(&d.name, t, 13.5, 400, c.text);
            self.text(&format!("{} free", bytes(free)), t.offset(0.0, 18.0), 11.5, 400, c.dim);
            let full = 1.0 - free as f32 / total.max(1) as f32;
            self.p.ring(r.right() - 24.0, r.cy(), 10.5, 3.5, full, if full > 0.92 { c.bad } else { c.accent }, c.track);
        }
        a.y + 10.0
    }
    /// Behind something in the hand. What it passes over does not shine through.
    fn lifted(&self, r: Rect, radius: f32) {
        let c = self.st.pal;
        self.p.fill(r, radius, if c.dark { smooth_core::color::rgb(0x2a2740) } else { Color::WHITE });
        self.p.stroke(r.inset(0.5, 0.5), radius, 1.0, c.accent);
    }
    fn label(&self, a: &mut Rect, s: &str) -> Rect {
        a.cut_top(8.0);
        let r = a.cut_top(28.0);
        self.text(s, rect(r.x + 10.0, r.y, r.w - 44.0, r.h), 12.0, 600, self.st.pal.faint);
        r
    }
    /// The words of a row, and what a click on it does.
    fn row(&mut self, r: Rect, name: &str, act: Act) {
        let c = self.st.pal;
        // The first one that leads here is lit, the others are not.
        if self.mark.is_none() && matches!(&act, Act::Go(p) if *p == self.st.tab().place) {
            self.mark = Some((r.inset(0.0, 1.0), 12.0, c.accent.alpha(0.24)));
        }
        let small = r.h < 32.0;
        let left = if small { 34.0 } else { 42.0 };
        let end = if matches!(act, Act::Go(Place::Space(_))) && !small { 36.0 } else { 6.0 };
        self.text(name, rect(r.x + left, r.y, r.w - left - end, r.h), if small { 12.5 } else { 13.5 }, 400, c.text);
        self.spot(r.inset(0.0, 1.0), if small { 9.0 } else { 12.0 }, act);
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
        if t.place.sorted() {
            let small = self.p.size.0 < 480.0;
            let w = if small { 36.0 } else { 80.0 };
            let r = a.cut_right(w + 4.0).center(w, 34.0);
            self.p.icon(g::SORT, rect(r.x + 8.0, r.y, 20.0, r.h), 14.0, c.dim);
            if !small {
                self.text("Sort", rect(r.x + 32.0, r.y, 32.0, r.h), 13.5, 400, c.text);
                self.p.icon(g::DOWN, rect(r.x + 60.0, r.y, 16.0, r.h), 8.0, c.dim);
            }
            self.spot(r, 10.0, Act::SortMenu);
        }
        if let Place::Folder(p) = &t.place {
            let r = a.cut_right(40.0).center(36.0, 34.0);
            self.button(g::NEW_FOLDER, r, 15.0, true, Act::NewFolder);
            let r = a.cut_right(38.0).center(36.0, 34.0);
            let on = st.shelf.pinned(&st.usual, p);
            self.p.icon(g::PIN, r, 15.0, if on { c.accent } else { c.dim });
            self.spot(r, 10.0, if on { Act::Unpin(p.clone()) } else { Act::Pin(p.clone()) });
        }
        let title = t.place.title();
        let w = self.p.measure(&title, 18.0, 600).min(a.w - 70.0).max(0.0) + 1.0;
        let r = a.cut_left(w);
        self.text(&title, r, 18.0, 600, c.text);
        if let Place::Space(n) = &t.place {
            self.spot(rect(r.x - 8.0, 11.0, r.w + 16.0, 34.0), 10.0, Act::NameSpace(n.clone()));
        }
        a.cut_left(12.0);
        if !t.loading {
            let n = t.shown.len();
            let say = match (t.query.trim().is_empty(), t.hunt.is_some()) {
                (true, _) => count(n, "item", "items"),
                (_, true) => format!("{n} found, still looking"),
                _ => format!("{n} found"),
            };
            self.text(&say, rect(a.x, a.y + 2.0, a.w, a.h), 12.5, 400, c.faint);
        }
        if !st.kept.grid {
            let sorted = t.place.sorted();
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
        let (icon, pale) = (self.st.kept.icon, if e.hidden || e.gone || self.st.cut.contains(&e.path) { 0.5 } else { 1.0 });
        let r = r.inset(4.0, 3.0);
        self.chosen(r, 14.0, on, focus);
        let wide = (r.w - 16.0).min(icon * 1.4);
        self.picture(e, rect(r.cx() - wide / 2.0, r.y + 9.0, wide, icon), pale, 8.0);
        let text = rect(r.x + 6.0, r.y + icon + 13.0, r.w - 12.0, 17.0);
        let col = c.text.alpha(c.text.a * pale);
        if e.found {
            // Where it is matters as much as the rest of its name.
            self.center(self.st.shown(e), text, 12.5, 400, col);
            let more = if e.said.is_empty() {
                if e.under.is_empty() {
                    "in this folder"
                } else {
                    &e.under
                }
            } else {
                &e.said
            };
            self.center(more, text.offset(0.0, 16.0), 11.5, 400, c.faint);
        }
        let (first, rest) = if e.found { Default::default() } else { two_lines(self.st.shown(e), |s| self.p.measure(s, 12.5, 400) <= text.w) };
        self.center(&first, text, 12.5, 400, col);
        self.center(&rest, text.offset(0.0, 16.0), 12.5, 400, col);
        if on {
            let (x, y) = (r.right() - 14.0, r.y + 14.0);
            self.p.circle(x, y, 9.0, c.accent);
            self.p.icon(g::CHECK, rect(x - 9.0, y - 9.0, 18.0, 18.0), 10.0, c.on_accent);
        }
    }
    fn line(&self, e: &Entry, r: Rect, on: bool, focus: bool) {
        let (c, pale) = (self.st.pal, if e.hidden || e.gone || self.st.cut.contains(&e.path) { 0.5 } else { 1.0 });
        self.chosen(r.inset(0.0, 1.0), 10.0, on, focus);
        let cols = Columns::new(r);
        self.picture(e, rect(r.x + 10.0, r.cy() - 10.0, 20.0, 20.0), pale, 3.0);
        let room = rect(cols.name.x, r.y, cols.name.w - 10.0, r.h);
        self.text(self.st.shown(e), room, 13.0, 400, c.text.alpha(c.text.a * pale));
        if e.found {
            let w = self.p.measure(self.st.shown(e), 13.0, 400) + 14.0;
            if room.w > w + 40.0 {
                let more = if e.said.is_empty() { e.under.clone() } else { format!("{}  {}", e.under, e.said) };
                self.text(more.trim(), rect(room.x + w, r.y, room.w - w, r.h), 12.0, 400, c.faint);
            }
        }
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
        let mut more = "";
        let (glyph, say) = match &t.error {
            _ if t.loading => return,
            Some(e) => (g::INFO, e.clone()),
            None if !t.query.is_empty() && t.hunt.is_some() => (g::SEARCH, "Looking in all the folders below".into()),
            None if !t.query.is_empty() => (g::SEARCH, format!("Nothing here matches \"{}\".", t.query)),
            None if t.place.space().is_some() => {
                more = "They stay where they are. A workspace only keeps them at hand.";
                (g::SPACE, "Drag files and folders here".into())
            }
            None => {
                more = "Drop something here, or make a folder with Ctrl Shift N.";
                (g::FOLDER, "This folder is empty.".into())
            }
        };
        self.p.icon(glyph, rect(a.x, a.cy() - 60.0, a.w, 50.0), 34.0, c.faint);
        self.center(&say, rect(a.x + 20.0, a.cy(), a.w - 40.0, 24.0), 14.0, 400, c.dim);
        self.center(more, rect(a.x + 20.0, a.cy() + 26.0, a.w - 40.0, 20.0), 12.5, 400, c.faint);
    }

    /// Returns how high everything is, if that may be more than there is room for.
    pub fn details(&mut self) -> f32 {
        let (c, st, t) = (self.st.pal, self.st, self.st.tab());
        let mut a = self.p.area().inset(18.0, 0.0);
        if let Some((p, path)) = st.paper().zip(st.beside.as_deref()) {
            return self.beside(p, path, a);
        }
        if let Some((p, path)) = st.page().zip(t.place.note()) {
            self.note_details(p, path, a);
            return 0.0;
        }
        if let Some((k, e)) = st.peek.as_ref().zip(t.selected().first()).filter(|(k, e)| k.path == e.path && t.sel.len() == 1) {
            return self.peek(k, e, a);
        }
        let head = a.cut_top(56.0);
        self.text("Details", head, 16.0, 600, c.text);
        let chosen = t.selected();
        let here = Entry { name: t.place.title(), path: t.place.folder().map(PathBuf::from).unwrap_or_default(), dir: true, kind: "File folder".into(), ..Default::default() };
        let show = show_room(self.p.size.0, self.p.size.1);
        a.cut_top(show.h + 14.0);
        if let [e] = chosen[..] {
            if matches!(look::kind(e), Some(look::Kind::Film | look::Kind::Sound)) {
                let r = a.cut_top(44.0);
                self.player(r, st.film.as_ref().filter(|f| f.path == e.path));
            }
        }
        let (title, sub, facts): (String, String, Vec<(&str, String)>) = match chosen[..] {
            [] => {
                match t.place {
                    Place::Folder(_) => self.picture(&here, show.center(96.0, 96.0), 1.0, 0.0),
                    _ => self.place_icon(&t.place, show),
                }
                let files = t.shown.iter().filter(|&&i| !t.all[i].dir);
                let (n, size) = files.fold((0, 0), |(n, s), &i| (n + 1, s + t.all[i].size));
                let mut f = vec![];
                if t.place.sorted() && !t.loading {
                    f = vec![("Folders", (t.shown.len() - n).to_string()), ("Files", n.to_string()), ("Size of files", bytes(size))];
                }
                (
                    here.name.clone(),
                    if t.place.folder().is_some() {
                        here.kind.clone()
                    } else if t.place.space().is_some() {
                        "Workspace".into()
                    } else {
                        count(t.shown.len(), "item", "items")
                    },
                    f,
                )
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
        0.0
    }
    /// What starts and stops a film, and how far it is.
    fn player(&mut self, mut a: Rect, f: Option<&Film>) {
        let c = self.st.pal;
        let b = a.cut_left(34.0).center(34.0, 34.0);
        self.p.fill(b, 17.0, c.accent);
        self.p.icon(if f.is_some_and(|f| f.on) { g::PAUSE } else { g::PLAY }, b, 14.0, c.on_accent);
        self.spot(b, 17.0, Act::Play);
        let (at, long) = f.map_or((0.0, 0.0), |f| (f.at, f.long));
        if long <= 0.0 {
            return self.text(if f.is_some() { "" } else { "Play here" }, rect(a.x + 12.0, a.y, a.w, a.h), 13.0, 400, c.dim);
        }
        let t = |s: f32| format!("{}:{:02}", s as u32 / 60, s as u32 % 60);
        let r = a.cut_right(84.0);
        self.right(&format!("{} / {}", t(at), t(long)), r, 12.0, c.dim);
        let line = rect(a.x + 12.0, a.cy() - 2.0, (a.w - 16.0).max(10.0), 4.0);
        self.p.fill(line, 2.0, c.track);
        let done = line.w * (at / long).clamp(0.0, 1.0);
        self.p.fill(rect(line.x, line.y, done, line.h), 2.0, c.accent);
        self.p.circle(line.x + done, line.cy(), 5.5, c.accent);
        self.spot(rect(line.x, a.y, line.w, a.h), 0.0, Act::Seek);
    }
    /// A note to be written next to the files.
    fn beside(&mut self, p: &Page, path: &Path, mut a: Rect) -> f32 {
        let c = self.st.pal;
        a.cut_top(14.0);
        let mut top = a.cut_top(34.0);
        let done = top.cut_right(66.0);
        self.p.fill(done, 12.0, c.accent);
        self.center("Done", done, 13.0, 600, c.on_accent);
        self.spot(done, 12.0, Act::Beside);
        top.cut_right(4.0);
        let r = top.cut_right(34.0);
        self.button(g::WIDER, r, 14.0, true, Act::Open);
        top.cut_right(8.0);
        self.text(&vault::name(path), top, 17.0, 600, c.text);
        let mut r = a.cut_top(26.0);
        for (glyph, act) in [(g::TASK, Act::Task), (g::LINK, Act::NoteLink), (g::CODE, Act::Around("`")), (g::ITALIC, Act::Around("*")), (g::BOLD, Act::Around("**"))] {
            let b = r.cut_right(26.0);
            self.p.icon(glyph, b, 12.5, c.dim);
            self.spot(b, 8.0, act);
        }
        let (say, col) = saved(p, c);
        self.text(say, r, 12.5, 400, col);
        a.cut_top(6.0);
        let r = a.cut_top(1.0);
        self.p.fill(r, 0.0, c.line);
        self.page_of(p, path, -PEEK, p.high);
        PEEK + p.high + BELOW
    }
    /// A file to be read next to the files.
    fn peek(&mut self, k: &Peek, e: &Entry, mut a: Rect) -> f32 {
        let (c, st) = (self.st.pal, self.st);
        a.cut_top(14.0);
        let mut top = a.cut_top(34.0);
        let open = top.cut_right(66.0);
        self.p.fill(open, 12.0, c.accent.alpha(if c.dark { 0.24 } else { 0.16 }));
        self.center("Open", open, 13.0, 600, c.text);
        self.spot(open, 12.0, Act::Open);
        if matches!(k.body, Some(Ok(Body::Note(_)))) {
            top.cut_right(4.0);
            let r = top.cut_right(34.0);
            self.button(g::EDIT, r, 14.0, true, Act::Beside);
        }
        top.cut_right(8.0);
        let name = if matches!(k.body, Some(Ok(Body::Note(_)))) { vault::name(&e.path) } else { e.name.clone() };
        self.text(&name, top, 17.0, 600, c.text);
        let r = a.cut_top(22.0);
        let mut say = format!("{}, {}", bytes(e.size), when(e.modified, st.clock, st.h24));
        if let Some(Ok(Body::Sheets(_, of))) = &k.body {
            say = format!("{}, {say}", count(*of as usize, "page", "pages"));
        }
        self.text(&say, r, 12.5, 400, c.dim);
        a.cut_top(10.0);
        let r = a.cut_top(1.0);
        self.p.fill(r, 0.0, c.line);
        let mut more = k.cut.then(|| "Open it to read the rest".to_string());
        let end = match &k.body {
            None => a.y,
            Some(Err(why)) => {
                a.cut_top(12.0);
                let r = a.cut_top(60.0);
                self.p.text(why, r, TextStyle { wrap: true, ..style(13.0, 400, c.dim, Align::Left) });
                a.y
            }
            Some(Ok(Body::Note(p))) => {
                self.page_of(p, &k.path, -k.y, p.high);
                k.y + p.high
            }
            Some(Ok(Body::Code(p))) => {
                let top = a.y + 12.0;
                for l in &p.lines {
                    self.p.rich(&l.text, a.x, top + l.y, |n| match l.shades.get(n).unwrap_or(&Shade::Plain) {
                        Shade::Plain => c.text,
                        Shade::Word => c.accent.mix(c.text, 0.15),
                        Shade::Key => c.accent.mix(c.text, 0.45),
                        Shade::Text => c.good,
                        Shade::Number => c.warn,
                        Shade::Remark => c.faint,
                    });
                }
                if p.lines.is_empty() {
                    self.text("There is nothing in it.", rect(a.x, top, a.w, 20.0), 13.0, 400, c.faint);
                }
                more = p.cut.then(|| "Open it to read the rest".to_string());
                top + p.high.max(20.0) + 8.0
            }
            Some(Ok(Body::Sheets(v, of))) => {
                // No surface is higher than this.
                let most = 15_000.0 / self.p.scale;
                let (mut y, mut n) = (a.y + 12.0, 0);
                for b in v {
                    let h = a.w * b.h as f32 / b.w.max(1) as f32;
                    if n > 0 && y + h > most {
                        break;
                    }
                    self.p.image(b, rect(a.x, y, a.w, h), 6.0, 1.0);
                    y += h + 12.0;
                    n += 1;
                }
                let left = *of as usize - n.min(*of as usize);
                if left > 0 && n == v.len().max(n) && v.len() as u32 >= SHEETS.min(*of) {
                    more = Some(format!("Open it for {}", count(left, "more page", "more pages")));
                }
                y
            }
        };
        let Some(say) = more else { return end + 14.0 };
        let r = rect(a.x, end, a.w, 34.0);
        self.p.fill(r, 12.0, c.well);
        self.center(&say, r, 13.0, 400, c.text);
        self.spot(r, 12.0, Act::Open);
        end + 48.0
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

    pub fn jump(&mut self) {
        let (c, st) = (self.st.pal, self.st);
        let (Some((Field::Jump, b)), Some(j)) = (&st.edit, &st.jump) else { return };
        let mut a = self.p.area();
        let field = a.cut_top(JUMP_FIELD);
        self.p.icon(g::SEARCH, rect(field.x + 18.0, field.y, 24.0, field.h), 17.0, c.dim);
        self.typing(b, rect(field.x + 54.0, field.y, field.w - 76.0, field.h), 14.0, "Type a few letters of a file, folder or note");
        self.p.fill(rect(a.x + 16.0, a.y, a.w - 32.0, 1.0), 0.0, c.line);
        a = rect(a.x + 8.0, a.y + 4.0, a.w - 16.0, a.h);
        if j.hits.is_empty() {
            let say = if j.ready { "Nothing is called that" } else { "Looking" };
            let r = a.cut_top(JUMP_ROW);
            self.text(say, rect(r.x + 14.0, r.y, r.w, r.h), 13.5, 400, c.faint);
            return;
        }
        for (n, i) in j.hits.iter().enumerate() {
            let (e, r) = (&j.pool[*i], a.cut_top(JUMP_ROW));
            let on = n == j.at;
            if on {
                self.p.fill(r.inset(0.0, 1.0), 12.0, c.accent.alpha(0.24));
                self.p.icon(g::ENTER, rect(r.right() - 34.0, r.y, 20.0, r.h), 13.0, c.dim);
            }
            self.picture(e, rect(r.x + 12.0, r.cy() - 13.0, 26.0, 26.0), 1.0, 5.0);
            let t = rect(r.x + 50.0, r.y + 5.0, r.w - 94.0, 19.0);
            self.text(&e.name, t, 13.5, if on { 600 } else { 400 }, c.text);
            self.text(&e.under, t.offset(0.0, 17.0), 11.5, 400, c.faint);
            self.spot(r.inset(0.0, 1.0), 12.0, Act::JumpTo(n));
        }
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
            let (say, col) = saved(p, c);
            self.text(say, rect(a.x, a.y + 2.0, a.w, a.h), 12.5, 400, col);
        }
    }
    /// What lies between two heights of a note. The painter's origin is at `top`.
    pub fn page(&mut self, top: f32, bottom: f32) {
        let st = self.st;
        if let Some(p) = st.page() {
            self.page_of(p, st.tab().place.note().unwrap_or(Path::new("")), top, bottom);
        }
    }
    fn page_of(&mut self, p: &Page, here: &Path, top: f32, bottom: f32) {
        let (c, st) = (self.st.pal, self.st);
        // Until its neighbours are known, no link looks like it leads nowhere.
        let known = st.vault.root == vault::root(here);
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
                        Link::Note(to) if known && st.vault.find(to, here).is_none() => c.accent.alpha(0.6),
                        _ => c.accent,
                    },
                    x if x & md::TAG != 0 => c.accent,
                    _ if done || b.kind == Kind::Quote || b.kind == Kind::Fence => c.dim,
                    _ => c.text,
                }
            });
        }
        if p.note.lines.len() == 1 && p.note.lines[0].is_empty() && top <= 0.0 {
            self.text(if p.read { "Nothing is written here yet." } else { "Write something" }, rect(p.x, 12.0 - top, p.w, 25.0), 15.0, 400, c.faint);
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

    pub fn tip(&mut self) {
        let c = self.st.pal;
        if let Some(t) = &self.st.tip {
            self.center(t, self.p.area().inset(10.0, 0.0), 12.5, 400, c.text);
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

/// Whether what was written is on the disk.
fn saved(p: &Page, c: Palette) -> (&'static str, Color) {
    match (p.stuck, p.note.changed()) {
        (true, _) => ("Not saved", c.bad),
        (_, true) => ("Writing", c.faint),
        _ => ("Saved", c.faint),
    }
}
/// Where a note begins that is read or written next to the files, and the room below its last line.
pub const PEEK: f32 = 84.0;
pub const BELOW: f32 = 60.0;
/// How many pages of a file are shown.
pub const SHEETS: u32 = 6;
/// Where the picture of a file is in the details, by the size of those.
pub fn show_room(w: f32, h: f32) -> Rect {
    rect(18.0, 56.0, w - 36.0, ((h - 56.0) * 0.42).min(210.0))
}

/// What to say about a button, and with which keys it can be done as well.
pub fn tip(st: &State, a: &Act) -> Option<String> {
    let path = |p: &Path| p.to_string_lossy().into_owned();
    Some(match a {
        Act::Back => "Back  (Alt Left)".into(),
        Act::Forward => "Forward  (Alt Right)".into(),
        Act::Up => "Up one folder  (Alt Up)".into(),
        Act::Refresh => "Refresh  (F5)".into(),
        Act::Settings => "Settings  (Ctrl ,)".into(),
        Act::Edit(Field::Search) => "Names here and in all folders below, and words in notes  (Ctrl F)".into(),
        Act::Jump => "Recent files, and everything below this folder  (Ctrl P)".into(),
        Act::NewTab => "New tab  (Ctrl T)".into(),
        Act::CloseTab(_) => "Close  (Ctrl W)".into(),
        Act::NewFolder => "New folder  (Ctrl Shift N)".into(),
        Act::NewNote => "New note  (Ctrl N)".into(),
        Act::SortMenu => "Sort".into(),
        Act::Details if st.kept.details => "Hide details  (Alt P)".into(),
        Act::Details => "Show details  (Alt P)".into(),
        Act::Grid(true) => "Icons".into(),
        Act::Grid(false) => "List".into(),
        Act::Pin(_) => "Pin to the side".into(),
        Act::Unpin(_) => "Unpin".into(),
        Act::NewSpace => "New workspace".into(),
        Act::NameSpace(_) | Act::Rename => "Rename  (F2)".into(),
        Act::Fold(_) => "Show what is in it".into(),
        Act::Around("**") => "Bold  (Ctrl B)".into(),
        Act::Around("*") => "Italic  (Ctrl I)".into(),
        Act::Around(_) => "Code".into(),
        Act::Beside if st.beside.is_some() => "Back to the files  (Esc)".into(),
        Act::Beside => "Write here  (Ctrl E)".into(),
        Act::Open if st.beside.is_some() => "Open it with more room".into(),
        Act::NoteLink => "Link to a note  (Ctrl K)".into(),
        Act::Task => "Task  (Ctrl Enter)".into(),
        Act::TakeOut => "Take out of the workspace. The files stay".into(),
        Act::Delete => "To the Recycle Bin  (Del)".into(),
        Act::Tab(i) => match &st.tabs.get(*i)?.place {
            Place::Folder(p) | Place::Note(p) => path(p),
            _ => return None,
        },
        Act::Go(Place::Folder(p)) | Act::Show(p) | Act::Kept(_, p) => path(p),
        _ => return None,
    })
}
pub const TIP_HEIGHT: f32 = 32.0;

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
        if st.tab().place.space().is_none() {
            v.push((g::DELETE, "Delete", Act::Delete));
        }
    } else {
        v.push((g::LINK, "Copy path", Act::CopyPath));
    }
    if st.tab().place.space().is_some() {
        v.push((g::LESS, "Take out", Act::TakeOut));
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
    fn a_window_takes_over_how_files_are_shown_and_not_where_another_one_is() {
        let mut disk = Kept { place: "C:\\a".into(), window: Some([1, 2, 3, 4]), ..Default::default() };
        let mine = Kept { place: "C:\\b".into(), sort: Sort::Date, down: true, grid: false, ..Default::default() };
        assert!(!disk.same_view(&mine));
        disk.take_view(&mine);
        assert!(disk.same_view(&mine) && disk.sort == Sort::Date && disk.down && !disk.grid);
        assert_eq!((disk.place.as_str(), disk.window), ("C:\\a", Some([1, 2, 3, 4])));
    }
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

//! What the explorer decides without asking Windows: places, tabs, order, selection, where things go.
use serde::{Deserialize, Serialize};
use smooth_core::config::Top;
use smooth_core::date::{clock, minutes, Date};
use smooth_core::search;
use smooth_core::{rect, Rect};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Home,
    Gallery,
    Computer,
    Folder(PathBuf),
    /// A workspace, by its name.
    Space(String),
    /// A file that is read and written here.
    Note(PathBuf),
}

const SPACE: &str = "workspace:";

impl Place {
    /// What somebody typed, or what was saved.
    pub fn parse(s: &str) -> Place {
        let s = s.trim().trim_matches('"');
        match s.to_lowercase().as_str() {
            "" | "home" => Place::Home,
            "gallery" => Place::Gallery,
            "this pc" => Place::Computer,
            low if low.starts_with(SPACE) => Place::Space(s[SPACE.len()..].trim().into()),
            // `C:` alone means the folder the program was in on that drive, which nobody wants.
            _ if s.len() == 2 && s.ends_with(':') => Place::Folder(format!("{}\\", s.to_uppercase()).into()),
            _ => {
                let s = s.replace('/', "\\");
                let cut = s.trim_end_matches('\\');
                Place::Folder(if cut.ends_with(':') { format!("{cut}\\") } else { cut.to_string() }.into())
            }
        }
    }
    pub fn text(&self) -> String {
        match self {
            Place::Home => "Home".into(),
            Place::Gallery => "Gallery".into(),
            Place::Computer => "This PC".into(),
            Place::Space(n) => format!("{SPACE}{n}"),
            Place::Folder(p) | Place::Note(p) => p.to_string_lossy().into_owned(),
        }
    }
    pub fn title(&self) -> String {
        match self {
            Place::Folder(p) => folder_name(p),
            Place::Note(p) => p.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            Place::Space(n) => n.clone(),
            other => other.text(),
        }
    }
    pub fn folder(&self) -> Option<&Path> {
        match self {
            Place::Folder(p) => Some(p),
            _ => None,
        }
    }
    pub fn note(&self) -> Option<&Path> {
        match self {
            Place::Note(p) => Some(p),
            _ => None,
        }
    }
    pub fn space(&self) -> Option<&str> {
        match self {
            Place::Space(n) => Some(n),
            _ => None,
        }
    }
    /// Home and the gallery come in an order that means something.
    pub fn sorted(&self) -> bool {
        matches!(self, Place::Folder(_) | Place::Space(_))
    }
    pub fn parent(&self) -> Option<Place> {
        match self {
            Place::Folder(p) | Place::Note(p) => Some(p.parent().filter(|p| !p.as_os_str().is_empty()).map_or(Place::Computer, |p| Place::Folder(p.into()))),
            _ => None,
        }
    }
    /// The way here, from the outside in.
    pub fn crumbs(&self) -> Vec<Place> {
        let mut v = vec![self.clone()];
        while let Some(p) = v[v.len() - 1].parent() {
            v.push(p);
        }
        v.reverse();
        v
    }
}

pub fn folder_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.to_string_lossy().trim_end_matches('\\').to_string(), |n| n.to_string_lossy().into_owned())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub size: u64,
    /// Local seconds; 0 if unknown.
    pub modified: i64,
    pub kind: String,
    pub hidden: bool,
    /// A workspace remembers it, but it is not there.
    pub gone: bool,
    /// A search found it somewhere else, in this folder, and maybe in this line.
    pub found: bool,
    pub under: String,
    pub said: String,
    /// Free and total bytes of a drive.
    pub space: Option<(u64, u64)>,
}

impl Entry {
    pub fn ext(&self) -> String {
        if self.dir {
            return String::new();
        }
        self.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
    }
    /// Something Windows can draw a picture of the inside of.
    /// Looks like every other file with its ending. Others may have an icon or a small picture of their own.
    pub fn plain(&self) -> bool {
        const PLAIN: [&str; 40] = [
            "txt", "log", "ini", "cfg", "conf", "toml", "json", "xml", "yml", "yaml", "csv", "dll", "sys", "dat", "bin", "db", "tmp", "bak", "lock", "js", "ts", "tsx", "jsx", "css", "rs", "py", "c",
            "h", "cpp", "hpp", "cs", "java", "go", "sh", "bat", "cmd", "ps1", "nls", "mui", "zip",
        ];
        !self.dir && !self.gone && PLAIN.contains(&self.ext().as_str())
    }
    pub fn pictured(&self) -> bool {
        const KNOWN: [&str; 19] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "avif", "heic", "tif", "tiff", "ico", "svg", "mp4", "mov", "mkv", "webm", "avi", "wmv", "m4v"];
        KNOWN.contains(&self.ext().as_str())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Name,
    Date,
    Kind,
    Size,
}

/// `a2` before `a10`, and capitals do not matter.
pub fn natural(a: &str, b: &str) -> Ordering {
    // This runs hundreds of thousands of times for a large folder, so it takes nothing apart that it need not.
    fn number(s: &str) -> (&str, &str) {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        (s[..n].trim_start_matches('0'), &s[n..])
    }
    let (mut x, mut y) = (a, b);
    loop {
        match (x.chars().next(), y.chars().next()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let ((m, r), (n, t)) = (number(x), number(y));
                match m.len().cmp(&n.len()).then_with(|| m.cmp(n)) {
                    Ordering::Equal => (x, y) = (r, t),
                    o => return o,
                }
            }
            (Some(p), Some(q)) => {
                if p != q {
                    let o = if p.is_ascii() && q.is_ascii() { p.to_ascii_lowercase().cmp(&q.to_ascii_lowercase()) } else { p.to_lowercase().cmp(q.to_lowercase()) };
                    if o.is_ne() {
                        return o;
                    }
                }
                (x, y) = (&x[p.len_utf8()..], &y[q.len_utf8()..]);
            }
        }
    }
}

fn order(a: &Entry, b: &Entry, sort: Sort, down: bool, mixed: bool) -> Ordering {
    let by = match sort {
        Sort::Name => natural(&a.name, &b.name),
        Sort::Date => a.modified.cmp(&b.modified),
        Sort::Kind => a.kind.cmp(&b.kind),
        Sort::Size => a.size.cmp(&b.size),
    };
    let kind = if mixed { Ordering::Equal } else { b.dir.cmp(&a.dir) };
    kind.then(if down { by.reverse() } else { by }).then_with(|| natural(&a.name, &b.name))
}

/// How a click changes what is selected.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

pub struct Tab {
    pub place: Place,
    pub back: Vec<Place>,
    pub forward: Vec<Place>,
    pub all: Vec<Entry>,
    /// Which of them show, in order.
    pub shown: Vec<usize>,
    /// Positions in `shown`.
    pub sel: BTreeSet<usize>,
    pub anchor: usize,
    pub focus: Option<usize>,
    pub query: String,
    /// What was looked for in the place one came from.
    pub asked: Option<(Place, String)>,
    /// The number of a search that goes on.
    pub hunt: Option<u64>,
    pub scroll: f32,
    pub loading: bool,
    pub error: Option<String>,
    /// To be selected once the listing arrives.
    pub wanted: BTreeSet<PathBuf>,
    pub ticket: u64,
    /// Folders are among the files, and not before them.
    pub mixed: bool,
}

impl Tab {
    pub fn new(place: Place) -> Tab {
        Tab {
            place,
            back: vec![],
            forward: vec![],
            all: vec![],
            shown: vec![],
            sel: BTreeSet::new(),
            anchor: 0,
            focus: None,
            query: String::new(),
            asked: None,
            hunt: None,
            scroll: 0.0,
            loading: true,
            error: None,
            wanted: BTreeSet::new(),
            ticket: 0,
            mixed: false,
        }
    }
    fn land(&mut self, place: Place) {
        // Coming out of a folder, that folder is what one was looking at.
        let from = std::mem::replace(&mut self.place, place);
        self.wanted = from.folder().or(from.note()).filter(|_| from.parent().as_ref() == Some(&self.place)).map(|p| p.to_path_buf()).into_iter().collect();
        if !self.query.trim().is_empty() {
            self.asked = Some((from, std::mem::take(&mut self.query)));
        }
        self.hunt = None;
        self.all.clear();
        self.shown.clear();
        self.sel.clear();
        self.focus = None;
        self.query.clear();
        self.scroll = 0.0;
        self.loading = true;
        self.error = None;
    }
    pub fn go(&mut self, place: Place) {
        if place == self.place {
            return;
        }
        self.back.push(self.place.clone());
        self.forward.clear();
        self.land(place);
    }
    pub fn go_back(&mut self) -> bool {
        let Some(p) = self.back.pop() else { return false };
        self.forward.push(self.place.clone());
        let from = self.place.folder().or(self.place.note()).map(PathBuf::from);
        self.land(p);
        // Where one comes from is what one looks for, wherever it was listed.
        self.wanted.extend(from);
        // And what it was found with is still there.
        if let Some((_, q)) = self.asked.take_if(|a| a.0 == self.place) {
            self.query = q;
        }
        true
    }
    pub fn go_forward(&mut self) -> bool {
        let Some(p) = self.forward.pop() else { return false };
        self.back.push(self.place.clone());
        self.land(p);
        true
    }
    pub fn item(&self, i: usize) -> Option<&Entry> {
        self.all.get(*self.shown.get(i)?)
    }
    pub fn selected(&self) -> Vec<&Entry> {
        self.sel.iter().filter_map(|&i| self.item(i)).collect()
    }
    /// A listing came. What was selected stays so, if it is still there.
    pub fn fill(&mut self, list: Result<Vec<Entry>, String>, sort: Sort, down: bool, hidden: bool) {
        let mut keep: BTreeSet<PathBuf> = self.selected().iter().map(|e| e.path.clone()).collect();
        keep.append(&mut self.wanted);
        self.loading = false;
        match list {
            Ok(mut v) => {
                v.extend(self.all.drain(..).filter(|e| e.found));
                (self.all, self.error) = (v, None);
            }
            Err(e) => (self.all, self.error) = (vec![], Some(e)),
        }
        self.arrange_keeping(keep, sort, down, hidden);
    }
    /// A search has more. The first of it takes the place of what an earlier one found.
    pub fn more(&mut self, v: Vec<Entry>, first: bool, sort: Sort, down: bool, hidden: bool) {
        let mut keep: BTreeSet<PathBuf> = self.selected().iter().map(|e| e.path.clone()).collect();
        keep.append(&mut self.wanted.clone());
        if first {
            self.all.retain(|e| !e.found);
        }
        self.all.extend(v);
        self.arrange_keeping(keep, sort, down, hidden);
    }
    pub fn arrange(&mut self, sort: Sort, down: bool, hidden: bool) {
        let keep = self.selected().iter().map(|e| e.path.clone()).collect();
        self.arrange_keeping(keep, sort, down, hidden);
    }
    fn arrange_keeping(&mut self, keep: BTreeSet<PathBuf>, sort: Sort, down: bool, hidden: bool) {
        let all = &self.all;
        self.shown = (0..all.len()).filter(|&i| hidden || !all[i].hidden).filter(|&i| self.fits(&all[i])).collect();
        let q = self.query.trim();
        if !q.is_empty() {
            // What is right here comes before what is somewhere below. The best of that comes first, unless another order is asked for.
            let rank = |e: &Entry| -search::score(q, &e.name).unwrap_or(i32::MIN + 1);
            let mut v: Vec<(bool, i32, usize)> = self.shown.iter().map(|&i| (all[i].found, if all[i].found { rank(&all[i]) } else { 0 }, i)).collect();
            let sorted = self.place.sorted();
            v.sort_by(|a, b| {
                let by = if a.0 && sort == Sort::Name { a.1.cmp(&b.1) } else { Ordering::Equal };
                let (x, y) = (&all[a.2], &all[b.2]);
                a.0.cmp(&b.0).then(by).then_with(|| if sorted || a.0 { order(x, y, sort, down, self.mixed) } else { a.2.cmp(&b.2) })
            });
            self.shown = v.into_iter().map(|x| x.2).collect();
        } else if self.place.sorted() {
            self.shown.sort_by(|&a, &b| order(&all[a], &all[b], sort, down, self.mixed));
        }
        self.sel = (0..self.shown.len()).filter(|&i| keep.contains(&all[self.shown[i]].path)).collect();
        self.focus = self.sel.first().copied();
        self.anchor = self.focus.unwrap_or(0);
    }
    /// Whether something is what is looked for.
    fn fits(&self, e: &Entry) -> bool {
        let q = self.query.trim();
        if q.is_empty() {
            return !e.found;
        }
        search::score(q, &e.name).is_some() || !e.said.is_empty() && e.said.to_lowercase().contains(&q.to_lowercase())
    }
    pub fn click(&mut self, i: usize, m: Mods) {
        if m.shift {
            if !m.ctrl {
                self.sel.clear();
            }
            self.sel.extend(self.anchor.min(i)..=self.anchor.max(i));
        } else if m.ctrl {
            if !self.sel.remove(&i) {
                self.sel.insert(i);
            }
            self.anchor = i;
        } else {
            self.sel = BTreeSet::from([i]);
            self.anchor = i;
        }
        self.focus = Some(i);
    }
    /// The arrow keys; `by` is a number of places, and Ctrl moves without selecting.
    pub fn step(&mut self, by: isize, m: Mods) {
        let Some(last) = self.shown.len().checked_sub(1) else { return };
        // With nothing to start from, a long way down is the end, and anything else the beginning.
        let to = self.focus.map_or(if by > last as isize { last } else { 0 }, |f| (f as isize).saturating_add(by).clamp(0, last as isize) as usize);
        if m.ctrl && !m.shift {
            self.focus = Some(to);
        } else {
            self.click(to, Mods { ctrl: false, ..m });
        }
    }
    /// The next name that starts with what was typed. One letter goes on from the current item.
    pub fn typed(&mut self, text: &str) -> bool {
        let n = self.shown.len();
        let from = self.focus.map_or(0, |f| f + (text.chars().count() == 1) as usize);
        let low = text.to_lowercase();
        let hit = (0..n).map(|k| (from + k) % n).find(|&i| self.item(i).is_some_and(|e| e.name.to_lowercase().starts_with(&low)));
        if let Some(i) = hit {
            self.click(i, Mods::default());
        }
        hit.is_some()
    }
}

/// Where the items are, in units of the interface; the origin is the top left of the scrolled part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub cols: usize,
    pub cell: (f32, f32),
    pub pad: (f32, f32),
    pub count: usize,
}

impl Grid {
    pub fn icons(w: f32, icon: f32, count: usize) -> Grid {
        const PAD: f32 = 12.0;
        let room = (w - 2.0 * PAD).max(1.0);
        let cols = (room / (icon + 44.0).max(108.0)).floor().max(1.0);
        Grid { cols: cols as usize, cell: (room / cols, icon + 60.0), pad: (PAD, 4.0), count }
    }
    pub fn list(w: f32, count: usize, compact: bool) -> Grid {
        const PAD: f32 = 10.0;
        Grid { cols: 1, cell: ((w - 2.0 * PAD).max(1.0), if compact { 27.0 } else { 34.0 }), pad: (PAD, 2.0), count }
    }
    pub fn item(&self, i: usize) -> Rect {
        rect(self.pad.0 + (i % self.cols) as f32 * self.cell.0, self.pad.1 + (i / self.cols) as f32 * self.cell.1, self.cell.0, self.cell.1)
    }
    pub fn height(&self) -> f32 {
        self.count.div_ceil(self.cols) as f32 * self.cell.1 + 2.0 * self.pad.1
    }
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = (x - self.pad.0, y - self.pad.1);
        if x < 0.0 || y < 0.0 || x >= self.cell.0 * self.cols as f32 {
            return None;
        }
        let i = (y / self.cell.1) as usize * self.cols + ((x / self.cell.0) as usize).min(self.cols - 1);
        (i < self.count).then_some(i)
    }
    /// Everything between two heights.
    pub fn rows(&self, top: f32, bottom: f32) -> std::ops::Range<usize> {
        let row = |y: f32| ((y - self.pad.1) / self.cell.1).max(0.0);
        let (a, b) = (row(top) as usize * self.cols, row(bottom).ceil() as usize * self.cols);
        a.min(self.count)..b.min(self.count)
    }
    /// What a frame drawn with the mouse touches.
    pub fn within(&self, r: Rect) -> BTreeSet<usize> {
        self.rows(r.y, r.bottom())
            .filter(|&i| {
                let a = self.item(i).inset(6.0, 2.0);
                a.x < r.right() && a.right() > r.x && a.y < r.bottom() && a.bottom() > r.y
            })
            .collect()
    }
}

/// The islands of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Isles {
    /// Under the four at the top, unless each is one of its own.
    pub top: Option<Rect>,
    pub tabs: Rect,
    pub address: Rect,
    pub search: Rect,
    pub buttons: Rect,
    pub side: Option<Rect>,
    pub files: Rect,
    pub details: Option<Rect>,
}

/// Around the islands: the edge one resizes the window by, and room for the shadow.
pub const MARGIN: f32 = 14.0;
pub const GAP: f32 = 10.0;
pub const TOP: f32 = 52.0;
pub const TAB: f32 = 156.0;
pub const TAB_PLUS: f32 = 44.0;
/// With less than this for each, the tabs become wider than the side.
const TAB_LEAST: f32 = 40.0;

/// The least room the islands need to be of use.
pub const SIDE: (f32, f32) = (168.0, 460.0);
pub const PANE: f32 = 220.0;
pub const FILES: f32 = 320.0;

/// Which of the islands at the sides somebody wants, and how wide. 0 leaves that to the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sides {
    pub side: Option<f32>,
    pub details: Option<f32>,
}

pub fn isles(w: f32, h: f32, tabs: usize, want: Sides, style: Top) -> Isles {
    let mut all = rect(0.0, 0.0, w, h).inset(MARGIN, MARGIN);
    let mut top = all.cut_top(TOP);
    let mut under = None;
    match style {
        Top::Islands => {}
        Top::Joined => under = Some(top),
        Top::Edge => {
            // As high as the others, but from the very top.
            under = Some(rect(0.0, 0.0, w, TOP));
            top = rect(6.0, 0.0, w - 12.0, TOP);
            all = rect(all.x, all.y - MARGIN, all.w, all.h + MARGIN);
        }
    }
    all.cut_top(GAP);
    let or = |own: f32, auto: f32| if own > 0.0 { own } else { auto };
    // Each leaves enough for the others.
    let mut left = all.w - FILES;
    let mut side = want.side.map(|s| or(s, (w * 0.19).clamp(196.0, 250.0)).clamp(SIDE.0, SIDE.1)).filter(|_| left >= SIDE.0 + GAP);
    let need = side.map_or(0.0, |_| SIDE.0 + GAP);
    let details = want.details.filter(|_| left >= need + PANE + GAP).map(|d| or(d, (w * 0.26).clamp(292.0, 360.0)).clamp(PANE, left - need - GAP));
    if let Some(d) = details {
        left -= d + GAP;
    }
    side = side.map(|s| s.min(left - GAP).max(SIDE.0));
    let side = side.map(|s| {
        let s = all.cut_left(s);
        all.cut_left(GAP);
        s
    });
    let details = details.map(|d| {
        let d = all.cut_right(d);
        all.cut_right(GAP);
        d
    });
    // What is above begins and ends where the islands below do.
    let end = top.right();
    let from = details.map_or(end - if w < 900.0 { 120.0 } else { 172.0 } - GAP - (w * 0.2).clamp(120.0, 280.0), |d| d.x);
    let (mut last, mut first) = (rect(from, top.y, end - from, top.h), rect(top.x, top.y, from - GAP - top.x, top.h));
    let buttons = last.cut_right(if last.w < 172.0 + GAP + 110.0 { 110.0 } else { 172.0 });
    last.cut_right(GAP);
    // Many tabs need more than that. The way to the folder keeps enough to be read.
    let room = |each: f32| tabs as f32 * each + TAB_PLUS + 8.0;
    let most = first.w - GAP - 160.0;
    let wide = match side {
        Some(s) if room(TAB_LEAST) <= s.right() - first.x => s.right() - first.x,
        Some(s) => room(TAB).min(first.w * 0.55).max(s.right() - first.x),
        None => room(TAB).min(first.w * 0.55),
    };
    let tabs = first.cut_left(wide.min(most));
    first.cut_left(GAP);
    Isles { top: under, tabs, address: first, search: last, buttons, side, files: all, details }
}

pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 6] = ["bytes", "KB", "MB", "GB", "TB", "PB"];
    let (mut v, mut u) = (n as f64, 0);
    while v >= 999.5 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 || v >= 99.95 {
        format!("{v:.0} {}", UNITS[u])
    } else {
        let s = format!("{v:.1}");
        format!("{} {}", s.trim_end_matches(".0"), UNITS[u])
    }
}

pub fn when(t: i64, now: i64, h24: bool) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if t == 0 {
        return String::new();
    }
    let (d, today) = (Date::of(t), Date::of(now));
    match today.days() - d.days() {
        0 => format!("Today, {}", clock(minutes(t), h24)),
        1 => format!("Yesterday, {}", clock(minutes(t), h24)),
        _ => format!("{} {}, {}", MONTHS[(d.m as usize - 1) % 12], d.d, d.y),
    }
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(name: &str, size: u64, modified: i64) -> Entry {
        Entry { name: name.into(), path: format!(r"C:\t\{name}").into(), size, modified, ..Default::default() }
    }
    fn tab(names: &[&str]) -> Tab {
        let mut t = Tab::new(Place::parse(r"C:\t"));
        t.fill(Ok(names.iter().enumerate().map(|(i, n)| Entry { dir: n.starts_with('_'), ..file(n, i as u64, i as i64) }).collect()), Sort::Name, false, false);
        t
    }
    fn names(t: &Tab) -> Vec<&str> {
        (0..t.shown.len()).map(|i| t.item(i).unwrap().name.as_str()).collect()
    }
    #[test]
    fn typed_places() {
        assert_eq!(Place::parse("c:"), Place::Folder(r"C:\".into()));
        assert_eq!(Place::parse(r"C:\"), Place::Folder(r"C:\".into()));
        assert_eq!(Place::parse("\"E:/Work/\""), Place::Folder(r"E:\Work".into()));
        assert_eq!(Place::parse("This PC"), Place::Computer);
        for p in [Place::Home, Place::Gallery, Place::Computer, Place::Space("Trailer cut".into()), Place::Folder(r"C:\Users".into())] {
            assert_eq!(Place::parse(&p.text()), p);
        }
    }
    #[test]
    fn the_way_to_a_folder() {
        let c: Vec<String> = Place::parse(r"E:\Work\Smooth").crumbs().iter().map(|p| p.title()).collect();
        assert_eq!(c, ["This PC", "E:", "Work", "Smooth"]);
        let c: Vec<String> = Place::parse(r"\\nas\share\Films").crumbs().iter().map(|p| p.title()).collect();
        assert_eq!(c, ["This PC", r"\\nas\share", "Films"]);
    }
    #[test]
    fn what_a_search_finds_comes_after() {
        let mut t = tab(&["z plan.txt", "b.txt"]);
        t.query = "plan".into();
        let far = |n: &str, said: &str| Entry { found: true, under: "sub".into(), said: said.into(), path: format!(r"C:\t\sub\{n}").into(), ..file(n, 1, 1) };
        t.more(vec![far("my plan.md", ""), far("notes.md", "The plan is this"), far("plan.md", "")], true, Sort::Name, false, false);
        assert_eq!(names(&t), ["z plan.txt", "plan.md", "my plan.md", "notes.md"]);
        t.click(1, Mods::default());
        t.more(vec![far("plan b.md", "")], false, Sort::Name, false, false);
        assert_eq!(t.selected()[0].name, "plan.md");
        // Into a folder and back, it is still looked for.
        t.go(Place::parse(r"C:\t\sub"));
        assert!(t.query.is_empty());
        t.go_back();
        assert_eq!(t.query, "plan");
        t.query.clear();
        t.arrange(Sort::Name, false, false);
        assert!(t.shown.is_empty());
    }
    #[test]
    fn numbers_in_names_count() {
        assert_eq!(names(&tab(&["b.txt", "a10.txt", "A2.txt", "_z", "a2.txt", "a02b"])), ["_z", "A2.txt", "a2.txt", "a02b", "a10.txt", "b.txt"]);
        assert_eq!(natural("a", "a"), Ordering::Equal);
    }
    #[test]
    fn folders_stay_first_when_the_order_turns() {
        let mut t = tab(&["_x", "a", "b", "c"]);
        t.arrange(Sort::Size, true, false);
        assert_eq!(names(&t), ["_x", "c", "b", "a"]);
    }
    #[test]
    fn folders_among_files() {
        let mut t = tab(&["_x", "a", "z"]);
        t.mixed = true;
        t.arrange(Sort::Name, true, false);
        assert_eq!(names(&t), ["z", "a", "_x"]);
    }
    #[test]
    fn the_selection_survives_a_new_listing() {
        let mut t = tab(&["a", "b", "c"]);
        t.click(1, Mods::default());
        t.fill(Ok(vec![file("0", 0, 0), file("a", 0, 0), file("b", 0, 0)]), Sort::Name, false, false);
        assert_eq!(t.selected()[0].name, "b");
        assert_eq!(t.focus, Some(2));
    }
    #[test]
    fn clicks_with_and_without_keys() {
        let (ctrl, shift) = (Mods { ctrl: true, ..Default::default() }, Mods { shift: true, ..Default::default() });
        let mut t = tab(&["a", "b", "c", "d", "e"]);
        t.click(1, Mods::default());
        t.click(3, shift);
        assert_eq!(t.sel, BTreeSet::from([1, 2, 3]));
        t.click(2, shift);
        assert_eq!(t.sel, BTreeSet::from([1, 2]));
        t.click(4, ctrl);
        t.click(1, ctrl);
        assert_eq!(t.sel, BTreeSet::from([2, 4]));
        t.step(100, Mods::default());
        assert_eq!((t.sel.clone(), t.focus), (BTreeSet::from([4]), Some(4)));
        t.step(-1, shift);
        assert_eq!(t.sel, BTreeSet::from([3, 4]));
    }
    #[test]
    fn typing_finds_a_name() {
        let mut t = tab(&["apple", "banana", "berry", "cherry"]);
        assert!(t.typed("b") && t.focus == Some(1));
        assert!(t.typed("b") && t.focus == Some(2));
        assert!(t.typed("be") && t.focus == Some(2));
        assert!(!t.typed("x"));
        assert!(!tab(&[]).typed("a"));
    }
    #[test]
    fn back_forward_and_out_of_a_folder() {
        let mut t = Tab::new(Place::parse(r"C:\a"));
        t.go(Place::parse(r"C:\a\b"));
        t.go(Place::parse(r"C:\a"));
        assert!(t.wanted.contains(Path::new(r"C:\a\b")));
        assert!(t.go_back() && t.place == Place::parse(r"C:\a\b"));
        assert!(t.go_forward() && t.place == Place::parse(r"C:\a"));
        assert!(!t.go_forward());
        t.go(Place::Home);
        assert_eq!(t.back.len(), 3);
    }
    #[test]
    fn hidden_and_filtered() {
        let mut t = tab(&["notes.md", "photo.png"]);
        t.all[0].hidden = true;
        t.arrange(Sort::Name, false, false);
        assert_eq!(names(&t), ["photo.png"]);
        t.query = "note".into();
        t.arrange(Sort::Name, false, true);
        assert_eq!(names(&t), ["notes.md"]);
    }
    #[test]
    fn items_are_where_they_are_drawn() {
        for g in [Grid::icons(700.0, 72.0, 23), Grid::list(700.0, 23, false), Grid::list(700.0, 23, true), Grid::icons(40.0, 72.0, 3)] {
            for i in 0..g.count {
                let (x, y) = g.item(i).center_point();
                assert_eq!(g.at(x, y), Some(i));
                assert!(g.rows(y - 1.0, y + 1.0).contains(&i));
                assert!(g.item(i).bottom() <= g.height());
            }
            assert_eq!(g.at(20.0, g.height() + 5.0), None);
            assert_eq!(g.within(rect(0.0, 0.0, 700.0, 1e5)).len(), g.count);
        }
    }
    #[test]
    fn islands_never_overlap() {
        let wide = [None, Some(0.0), Some(100.0), Some(300.0), Some(5000.0)];
        let wants = wide.iter().flat_map(|&side| wide.iter().map(move |&details| Sides { side, details }));
        for (w, want) in [640.0, 720.0, 800.0, 1000.0, 1280.0, 2560.0].iter().flat_map(|&w| wants.clone().map(move |s| (w, s))) {
            for (tabs, style) in [1, 3, 20].into_iter().flat_map(|n| Top::ALL.iter().map(move |s| (n, *s))) {
                let i = isles(w, 700.0, tabs, want, style);
                assert!(i.files.w >= FILES - 0.1 || i.side.is_none() && i.details.is_none(), "{w} {want:?} {i:?}");
                assert_eq!((i.side.is_some(), i.details.is_some()), (want.side.is_some(), want.details.is_some() && (w > 759.0 || want.side.is_none())));
                let v: Vec<Rect> = [Some(i.tabs), Some(i.address), Some(i.search), Some(i.buttons), i.side, Some(i.files), i.details].into_iter().flatten().collect();
                for (n, a) in v.iter().enumerate() {
                    assert!(a.w > 90.0 && a.x >= 6.0 && a.right() <= w - 6.0 + 0.1, "{w} {tabs} {a:?}");
                    for b in &v[n + 1..] {
                        assert!(a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y, "{w} {a:?} {b:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn the_top_lines_up_with_what_is_below() {
        let own = Sides { side: Some(0.0), details: Some(0.0) };
        for (w, want) in [1000.0, 1280.0, 1920.0].iter().flat_map(|&w| [own, Sides { side: Some(287.0), details: Some(400.0) }].map(|s| (w, s))) {
            for tabs in 1..=3 {
                let i = isles(w, 700.0, tabs, want, Top::Islands);
                let (side, details) = (i.side.unwrap(), i.details.unwrap());
                assert_eq!((i.tabs.x, i.tabs.right()), (side.x, side.right()), "{w} {want:?}");
                assert!((i.address.x - i.files.x).abs() < 0.01 && (i.address.right() - i.files.right()).abs() < 0.01, "{w} {i:?}");
                assert!(i.search.x == details.x && (i.buttons.right() - details.right()).abs() < 0.01, "{w} {i:?}");
            }
            // More of them take some of the line next to them, and the other edges stay.
            let i = isles(w, 700.0, 12, want, Top::Islands);
            assert!(i.tabs.right() > i.side.unwrap().right() && (i.address.right() - i.files.right()).abs() < 0.01);
        }
        // Without the sides, the outer edges still are the same.
        let i = isles(1280.0, 700.0, 1, Sides::default(), Top::Islands);
        assert!(i.tabs.x == i.files.x && (i.buttons.right() - i.files.right()).abs() < 0.01);
    }
    #[test]
    fn keys_start_somewhere() {
        let entry = |n: &str| Entry { name: n.into(), path: n.into(), ..Default::default() };
        let mut t = Tab::new(Place::Folder("C:\\x".into()));
        t.fill(Ok(["a", "b", "c"].map(entry).into()), Sort::Name, false, false);
        t.step(3, Mods::default());
        assert_eq!(t.focus, Some(2));
        t.focus = None;
        t.step(1, Mods::default());
        assert_eq!(t.focus, Some(0));
    }
    #[test]
    fn sizes_and_dates() {
        assert_eq!(["0 bytes", "1 KB", "1.5 KB", "820 KB", "2.4 MB"].map(String::from), [0, 1024, 1536, 839_680, 2_516_582].map(bytes));
        assert_eq!(bytes(1_048_575), "1 MB");
        let now = Date::new(2026, 5, 14).at(700);
        assert_eq!(when(now - 60, now, true), "Today, 11:39");
        assert_eq!(when(now - 86_400, now, true), "Yesterday, 11:40");
        assert_eq!(when(Date::new(2026, 5, 7).at(5), now, true), "May 7, 2026");
        assert_eq!(when(0, now, true), "");
    }
}

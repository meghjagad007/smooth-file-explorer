//! The program behind the window: what happens, and what has to be drawn because of it.
mod beside;
mod film;
mod jump;
mod side;

use crate::code::Code;
use crate::disk::{self, Link, Msg, Pictures, Watch};
use crate::drag::{how, How, Wish};
use crate::hunt::Turn;
use crate::look::{self, Seen};
use crate::md::Link as To;
use crate::model::*;
use crate::note::{is_note, stamp, Note, Pos};
use crate::ops::{self, Job, Outcome, Undo};
use crate::pack;
use crate::page::{On, Page};
use crate::shelf::{Item as Thing, Shelf};
use crate::system;
use crate::vault;
use crate::view::*;
use smooth_compose::glass::{fade, go};
use smooth_compose::parts::{soft_edges, Caret, Frame};
use smooth_compose::{Backdrop, Bitmap, Gfx, Glass, GlassStyle, Layer, Shape};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Animations, Border, Clock, Config, Glass as Kind, MotionSpeed, MotionStyle, Saving, Start, Theme, Top};
use smooth_core::edit::{Move, TextBox};
use smooth_core::{rect, store, Rect};
use smooth_motion::{Animated, Motion, Speed, Spring, Style};
use smooth_platform::clipboard::{self, Clip};
use smooth_platform::util;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What only the window can do, once nobody is in the middle of anything.
pub enum Cmd {
    Minimise,
    Maximise,
    Quit,
    Title(String),
    Open(String),
    OpenWith(String),
    Reveal(String),
    Properties(String),
    Clip(Clip),
    /// Files to paste somewhere, and whether they are to leave where they are.
    Files(Vec<String>, bool),
    /// Take files along with the pointer, and whether they may leave where they are.
    Drag(Vec<String>, bool),
    /// Whatever other programs gave us is not needed any more.
    LetGo,
    Capture(bool),
    Cursor(Pointer),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    Arrow,
    Text,
    Hand,
    /// Something can be made wider.
    Wide,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Caption,
    Maximise,
    Client,
}

/// What the mouse holds.
enum Down {
    Spot(Isle, usize),
    Text(Field),
    /// A file, where it was taken, and whether the others are only let go of once it turns out to be a click.
    Item(usize, (f32, f32), Option<Mods>),
    /// Where the frame starts, in the coordinates of the files, and what was selected before.
    Band((f32, f32), BTreeSet<usize>),
    /// How far below the top of the bar it was taken.
    Bar(f32),
    /// Letters of a note are being selected.
    Page,
    /// The gap next to an island, and how far from its edge it was taken.
    Grip(Isle, f32),
    /// One of the pins or tabs, and how far from its beginning it was taken.
    Row(Isle, f32),
}

/// Where files that are held would go.
#[derive(Clone, Debug, PartialEq)]
enum Aim {
    Folder(PathBuf),
    /// Pinned, before the one with this number.
    Pin(usize),
    Space(String),
    NewSpace,
}

/// How to take something back.
enum Step {
    Files(Undo),
    /// The pins and workspaces as they were.
    Shelf(Shelf),
}
impl Step {
    fn name(&self) -> &'static str {
        match self {
            Step::Files(u) => u.name(),
            Step::Shelf(_) => "Undo last change",
        }
    }
}

/// Units of the files painted at a time.
const TILE: f32 = 420.0;
/// How high a pin is.
const PIN_ROW: f32 = 36.0;
/// Room at the end, so that the pill does not lie on the last files.
const TAIL: f32 = 76.0;

struct Panel {
    glass: Glass,
    /// Moves with the glass; everything of the island is in here.
    root: ContainerVisual,
    /// Holds what is painted, which may be higher than the island.
    scroller: ContainerVisual,
    layer: Layer,
    /// What is in front among others: a tab, a place.
    mark: Frame,
    hover: Frame,
    bar: Frame,
    spots: Vec<Spot>,
    /// In units, where it rests.
    at: Rect,
    scroll: Animated,
    /// How high everything in it is. 0: it fits.
    high: f32,
    /// The heights its edges were made soft for.
    soft: Option<(f32, f32)>,
    /// Pictures that were not there yet.
    missed: HashSet<disk::Key>,
}

impl Panel {
    fn new(gfx: &Rc<Gfx>, parent: &ContainerVisual, style: &GlassStyle, pal: &Palette, over: bool) -> Result<Panel> {
        const FAR: (f32, f32) = (16384.0, 16384.0);
        let glass = Glass::new(gfx, FAR)?;
        if over {
            glass.over()?;
        }
        glass.style(style, pal)?;
        let root = gfx.compositor.CreateContainerVisual()?;
        glass.pin(&root, FAR.0, FAR.1)?;
        glass.content.Children()?.InsertAtTop(&root)?;
        let layer = gfx.layer()?;
        let scroller = gfx.compositor.CreateContainerVisual()?;
        let frame = |c| Frame::new(gfx, FAR, 0.0, c);
        let (mark, hover, bar) = (frame(pal.glow)?, frame(pal.glow)?, frame(pal.faint)?);
        for v in [&mark.visual, &hover.visual] {
            scroller.Children()?.InsertAtTop(v)?;
        }
        scroller.Children()?.InsertAtTop(&layer.visual)?;
        root.Children()?.InsertAtTop(&scroller)?;
        root.Children()?.InsertAtTop(&bar.visual)?;
        parent.Children()?.InsertAtTop(&glass.root)?;
        Ok(Panel { glass, root, scroller, layer, mark, hover, bar, spots: vec![], at: Rect::default(), scroll: Animated::new(0.0), high: 0.0, soft: None, missed: HashSet::new() })
    }
    fn spot_at(&self, x: f32, y: f32) -> Option<usize> {
        self.spots.iter().rposition(|s| s.r.contains(x, y))
    }
    /// From the window to what is painted in here.
    fn inside(&self, x: f32, y: f32) -> (f32, f32) {
        (x - self.at.x, y - self.at.y + self.scroll.value(Instant::now()))
    }
    fn room(&self) -> f32 {
        Some(self.high - self.at.h).filter(|r| *r > 8.0).unwrap_or(0.0)
    }
}

struct Files {
    clip: ContainerVisual,
    /// The caret of a note, which goes along with it.
    caret: Caret,
    scroller: ContainerVisual,
    tiles: BTreeMap<usize, Strip>,
    /// Shown instead of files when there are none.
    none: Layer,
    empty: Option<bool>,
    hover: Frame,
    band: Frame,
    bar: Frame,
    scroll: Animated,
}

/// A piece of the files, painted as a whole.
struct Strip {
    layer: Layer,
    /// Pictures that were not there yet.
    missed: HashSet<disk::Key>,
    stale: bool,
}

/// Files held over the window.
struct Held {
    files: Vec<PathBuf>,
    loose: bool,
    at: (f32, f32),
    /// Where they would go, and how.
    aim: Option<(Aim, How)>,
    /// The tab they are over, and since when.
    tab: Option<(usize, Instant)>,
}
/// How long files are held over a tab before it opens.
const TAB_WAIT: Duration = Duration::from_millis(600);

struct Menu {
    panel: Panel,
    items: Vec<Item>,
    /// The one chosen with the keys.
    at: Option<usize>,
}

pub struct App {
    pub cmds: Vec<Cmd>,
    /// Milliseconds after which `tick` wants to be called.
    pub wait: Option<u32>,
    pub pointer: Pointer,
    /// How wide the pill is decides whether it has words.
    pill_words: bool,
    win: isize,
    st: State,
    gfx: Rc<Gfx>,
    link: Link,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    style: GlassStyle,
    lifted: GlassStyle,
    panels: Vec<(Isle, Panel)>,
    files: Files,
    menu: Option<Menu>,
    leaving: Vec<(Instant, Panel)>,
    caret: Caret,
    /// The caret of a note that is written in the details.
    side_caret: Caret,
    dpi: f32,
    /// Pixels for one unit.
    k: f32,
    /// How round corners are. 1: as they were drawn.
    round: f32,
    /// Of the window, in pixels.
    size: (i32, i32),
    dirty: HashSet<Isle>,
    /// The files have to be painted again, or everything placed again.
    redo: bool,
    relay: bool,
    placed: bool,
    down: Option<Down>,
    held: Option<Held>,
    mouse: Option<(f32, f32)>,
    watch: Option<Watch>,
    /// The first folder is being read already, and this watches it.
    early: Option<Option<Watch>>,
    tickets: u64,
    /// The next listing is of a place just entered.
    fresh: bool,
    typed: (String, Instant),
    high: u16,
    title: String,
    /// What the rows on the side are.
    rows: Vec<(Rect, Row)>,
    /// Shows that a gap can be moved, and where a pin would go.
    grip: Frame,
    insert: Frame,
    /// Where the button went down.
    pressed: (f32, f32),
    /// And whether no key was held with it.
    plain: bool,
    /// Places come from this side: 1 is deeper, -1 is back.
    way: f32,
    /// Places of tabs that were closed.
    closed: Vec<Place>,
    menu_at: (f32, f32),
    /// When to say what a button does.
    tip: Option<(Instant, Isle, usize)>,
    /// Where the text starts that is being typed, inside its island.
    text_x: f32,
    /// When `tick` is needed.
    due: Vec<Instant>,
    note_end: Instant,
    undo: Vec<Step>,
    /// How files were shown when that was last written.
    viewed: Kept,
    /// Jobs that have not ended yet.
    busy: usize,
    /// The window was closed, but there is work to finish.
    closing: bool,
    /// What gets a new name. A new folder first has to be listed.
    naming: Option<PathBuf>,
    naming_space: Option<String>,
    name_new: Option<PathBuf>,
    /// Bring what is selected into view once it is listed.
    show: bool,
    /// The clipboard as it was when files were cut.
    cut: u32,
    /// When what was written goes to the disk.
    save: Option<Instant>,
    /// A note that is getting another name: nothing is written until that is done.
    moving: Option<(PathBuf, PathBuf)>,
    /// The window was asked to go although something is not saved.
    warned: bool,
    active: bool,
    /// Searches below a folder: the last one, when the next starts, and whether nothing of it came yet.
    turn: Turn,
    hunt_at: Option<Instant>,
    hunt_first: bool,
    /// The same for going to a file.
    jump_turn: Turn,
    ask_at: Option<Instant>,
    /// And for looking into one.
    look_turn: Turn,
    player: Option<film::Player>,
}

fn kept_file() -> PathBuf {
    util::data_dir().join("explorer.json")
}
fn config_file() -> PathBuf {
    util::data_dir().join("config.toml")
}
fn shelf_file() -> PathBuf {
    util::data_dir().join("places.json")
}
fn quick(s: Option<Spring>) -> Option<Spring> {
    s.map(|s| Spring::new(s.omega, 1.0))
}
/// A path that leads to a note is that note.
fn opened(p: Place) -> Place {
    match p {
        Place::Folder(f) if is_note(&f) && f.is_file() => Place::Note(f),
        p => p,
    }
}
/// The old short names are not what files are called.
fn whole(p: Place) -> Place {
    match p {
        Place::Folder(f) => Place::Folder(ops::long(&f)),
        p => p,
    }
}
/// `%APPDATA%` and the like.
fn expand(s: &str) -> String {
    let mut out = s.to_string();
    for part in s.split('%').skip(1).step_by(2) {
        if let Ok(v) = std::env::var(part) {
            out = out.replace(&format!("%{part}%"), &v);
        }
    }
    out
}

impl App {
    pub fn kept() -> Kept {
        store::load(&kept_file())
    }
    pub fn keep(&mut self, window: [i32; 4], maximised: bool) {
        // How files are shown was written when it changed. Another window may have changed it since.
        let mut k = Self::kept();
        k.window = Some(window);
        k.maximised = maximised;
        k.place = self.st.tab().place.text();
        (k.accent, k.wall) = (self.st.kept.accent.clone(), self.st.kept.wall.clone());
        let _ = store::save(&kept_file(), &k);
    }
    /// How files are shown is written as soon as it changes, for the window that is opened next.
    fn keep_view(&mut self) {
        if self.st.kept.same_view(&self.viewed) {
            return;
        }
        self.viewed = self.st.kept.clone();
        let mut k = Self::kept();
        k.take_view(&self.viewed);
        let _ = store::save(&kept_file(), &k);
    }

    pub fn new(win: HWND, dpi: f32, kept: Kept, at: Option<String>) -> Result<App> {
        let link = Link::new(win);
        let prefs = smooth_core::config::Explorer::load(&config_file());
        let mut place = opened(whole(Place::parse(&expand(&at.unwrap_or_else(|| match prefs.start {
            Start::Last => kept.place.clone(),
            Start::Home => Place::Home.text(),
            Start::Computer => Place::Computer.text(),
        })))));
        // Another file is shown in its folder.
        let file = place.folder().filter(|p| !p.starts_with(r"\\") && p.is_file()).map(PathBuf::from);
        if let Some(p) = file.as_ref().and_then(|f| f.parent()) {
            place = Place::Folder(p.into());
        }
        let mut tab = Tab::new(place);
        tab.wanted.extend(file);
        let shelf: Shelf = store::load(&shelf_file());
        // Files are read while the window is made.
        let early = tab.place.note().is_none().then(|| {
            let place = tab.place.clone();
            let watch = place.folder().and_then(|p| Watch::new(&link, 1, p));
            let items = place.space().and_then(|n| shelf.space(n)).map(|s| s.items.clone()).unwrap_or_default();
            disk::list(&link, 1, place, items);
            watch
        });
        let viewed = kept.clone();
        let gfx = Gfx::new()?;
        let c = &gfx.compositor;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(win, false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let pal = Palette::new(true, Color::parse(&kept.accent).unwrap_or(Color::WHITE), 0.62);
        let plain = || GlassStyle::new(&gfx, Backdrop::Solid, dpi, (1.0, 1.0), (0.0, 1.0));
        let (style, lifted) = (plain()?, plain()?);
        let mut panels = vec![];
        for i in [Isle::Top, Isle::Tabs, Isle::Address, Isle::Search, Isle::Buttons, Isle::Side, Isle::Details, Isle::Files, Isle::Pill, Isle::Note, Isle::Name, Isle::Jump, Isle::Tip] {
            panels.push((i, Panel::new(&gfx, &root, &style, &pal, floats(i))?));
        }
        let host = &panels.iter().find(|p| p.0 == Isle::Files).unwrap().1;
        let (clip, scroller) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        clip.SetClip(&c.CreateInsetClip()?)?;
        host.root.Children()?.InsertAtTop(&clip)?;
        const FAR: (f32, f32) = (16384.0, 16384.0);
        let files = Files {
            caret: Caret::new(&gfx, pal.accent)?,
            none: gfx.layer()?,
            empty: None,
            hover: Frame::new(&gfx, FAR, 0.0, pal.glow)?,
            band: Frame::new(&gfx, FAR, 0.0, pal.accent.alpha(0.2))?,
            bar: Frame::new(&gfx, FAR, 0.0, pal.faint)?,
            tiles: BTreeMap::new(),
            scroll: Animated::new(0.0),
            clip,
            scroller,
        };
        let kids = files.clip.Children()?;
        kids.InsertAtTop(&files.hover.visual)?;
        kids.InsertAtTop(&files.scroller)?;
        kids.InsertAtTop(&files.none.visual)?;
        kids.InsertAtTop(&files.band.visual)?;
        kids.InsertAtTop(&files.bar.visual)?;
        let caret = Caret::new(&gfx, pal.text)?;
        caret.visual.SetIsVisible(false)?;
        root.Children()?.InsertAtTop(&caret.visual)?;
        let side_caret = Caret::new(&gfx, pal.accent)?;
        side_caret.visual.SetIsVisible(false)?;
        panels.iter().find(|p| p.0 == Isle::Details).unwrap().1.scroller.Children()?.InsertAtTop(&side_caret.visual)?;
        let grip = Frame::new(&gfx, FAR, 0.0, pal.faint)?;
        root.Children()?.InsertAtTop(&grip.visual)?;
        let insert = Frame::new(&gfx, FAR, 0.0, pal.accent)?;
        panels.iter().find(|p| p.0 == Isle::Side).unwrap().1.scroller.Children()?.InsertAtTop(&insert.visual)?;

        let known: Vec<Entry> = disk::known().into_iter().map(|(name, path)| Entry { name: name.into(), path, dir: true, ..Default::default() }).collect();
        let usual = known.iter().map(|k| Thing { path: k.path.clone(), dir: true }).collect();
        let pics = RefCell::new(Pics::new(Pictures::new(&link)));
        let motion = Motion { style: Style::Springy, speed: Speed::Normal, reduced: false };
        let mut a = App {
            cmds: vec![],
            wait: None,
            pointer: Pointer::Arrow,
            pill_words: false,
            win: util::id(win),
            st: State {
                prefs,
                tabs: vec![tab],
                now: 0,
                kept,
                pal,
                motion,
                h24: true,
                clock: util::local_now(),
                drives: vec![],
                known,
                edit: None,
                note: None,
                cut: HashSet::new(),
                firm: ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "USERPROFILE", "PUBLIC", "APPDATA", "LOCALAPPDATA"]
                    .iter()
                    .filter_map(std::env::var_os)
                    .map(PathBuf::from)
                    .collect(),
                hover: None,
                maximised: false,
                shelf,
                usual,
                lift: None,
                slides: vec![],
                peek: None,
                beside: None,
                tip: None,
                jump: None,
                film: None,
                pages: HashMap::new(),
                vault: Default::default(),
                pics,
            },
            gfx,
            link,
            _target: target,
            root,
            style,
            lifted,
            panels,
            files,
            menu: None,
            leaving: vec![],
            caret,
            side_caret,
            dpi,
            k: dpi,
            round: 1.0,
            size: (0, 0),
            dirty: HashSet::new(),
            redo: false,
            relay: true,
            placed: false,
            down: None,
            held: None,
            mouse: None,
            watch: None,
            early,
            tickets: 0,
            fresh: true,
            typed: (String::new(), Instant::now()),
            high: 0,
            title: String::new(),
            rows: vec![],
            grip,
            insert,
            pressed: (0.0, 0.0),
            plain: true,
            way: 0.0,
            closed: vec![],
            menu_at: (0.0, 0.0),
            tip: None,
            text_x: 0.0,
            due: vec![],
            note_end: Instant::now(),
            undo: vec![],
            viewed,
            busy: 0,
            closing: false,
            naming: None,
            naming_space: None,
            name_new: None,
            show: false,
            cut: 0,
            save: None,
            moving: None,
            warned: false,
            active: true,
            turn: Turn::default(),
            hunt_at: None,
            hunt_first: false,
            jump_turn: Turn::default(),
            ask_at: None,
            look_turn: Turn::default(),
            player: None,
        };
        a.look(false);
        a.load();
        disk::look_up_drives(&a.link);
        Ok(a)
    }

    fn panel(&self, i: Isle) -> &Panel {
        if let (Isle::Menu, Some(m)) = (i, &self.menu) {
            return &m.panel;
        }
        &self.panels.iter().find(|p| p.0 == i).unwrap().1
    }
    fn panel_mut(&mut self, i: Isle) -> &mut Panel {
        if let (Isle::Menu, Some(m)) = (i, &mut self.menu) {
            return &mut m.panel;
        }
        &mut self.panels.iter_mut().find(|p| p.0 == i).unwrap().1
    }
    fn all_dirty(&mut self) {
        self.dirty.extend(self.panels.iter().map(|p| p.0));
        self.redo = true;
    }
    fn after(&mut self, ms: u32) {
        self.due.push(Instant::now() + Duration::from_millis(ms as u64));
        self.wake();
    }
    fn wake(&mut self) {
        self.wait = self.due.iter().min().map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
    }

    /// Colours, glass and movement: the ones chosen in Smooth, which this belongs to.
    pub fn look(&mut self, again: bool) {
        let sys = util::system_look();
        let cfg = Config::load(&config_file());
        let dark = match cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => sys.dark,
        };
        let accent = match cfg.look.accent.as_str() {
            "windows" => sys.accent.map(|c| smooth_core::color::readable(smooth_core::color::rgb(c))),
            c => Color::parse(c),
        };
        let mut pal = Palette::new(dark, accent.or_else(|| Color::parse(&self.st.kept.accent)).unwrap_or(Color::WHITE), cfg.look.tint);
        let line = match cfg.look.border {
            Border::Normal => None,
            Border::Clear if dark => Some(Color::WHITE.alpha(0.45)),
            Border::Clear => Some(Color::BLACK.alpha(0.30)),
            Border::Off => Some(Color::WHITE.alpha(0.0)),
        };
        if let Some(line) = line {
            pal.rim = (line, line.alpha(line.a * 0.6));
        }
        // A contrast theme of Windows comes before what somebody likes.
        if let Some(c) = util::contrast() {
            pal = Palette::contrast(c);
        }
        let saving = match cfg.look.saving {
            Saving::Windows => smooth_platform::power::battery().is_some_and(|b| b.saver),
            Saving::Always => true,
            Saving::Never => false,
        };
        self.st.pal = pal;
        self.st.motion = Motion {
            style: if cfg.look.style == MotionStyle::Calm || saving { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: match cfg.look.animations {
                Animations::Windows => !sys.animations,
                Animations::On => false,
                Animations::Off => true,
            },
        };
        self.st.h24 = match cfg.general.clock {
            Clock::Auto => sys.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        };
        self.k = self.dpi * cfg.general.size / 100.0;
        self.gfx.shared.set_family(&cfg.look.font);
        let solid = !sys.transparency || saving || !util::live_glass() || cfg.look.glass == Kind::Solid || pal.edge.is_some();
        let backdrop = || if solid { Backdrop::Solid } else { Backdrop::Live };
        self.round = cfg.look.corners / 100.0;
        let dark_by = if pal.edge.is_some() { 0.0 } else { cfg.look.shadows / 100.0 };
        let shadow = (if dark { 0.8 } else { 0.4 } * dark_by, self.round);
        let made = GlassStyle::reaching(&self.gfx, backdrop(), self.k, shadow, (0.0, 1.0), MARGIN).and_then(|s| Ok((s, GlassStyle::new(&self.gfx, backdrop(), self.k, shadow, (0.0, 1.0))?)));
        if let Ok((s, l)) = made {
            (self.style, self.lifted) = (s, l);
        }
        for (i, p) in &self.panels {
            let _ = p.glass.style(if floats(*i) { &self.lifted } else { &self.style }, &pal);
            let _ = p.hover.color(&self.gfx, pal.glow);
            let _ = p.bar.color(&self.gfx, pal.faint.alpha(pal.faint.a * 0.6));
        }
        let _ = self.insert.color(&self.gfx, pal.accent);
        let f = &self.files;
        let _ = f.hover.color(&self.gfx, pal.glow);
        let _ = f.band.color(&self.gfx, pal.accent.alpha(0.2));
        let _ = f.bar.color(&self.gfx, pal.faint.alpha(pal.faint.a * 0.6));
        let bare = cfg.explorer.top != Top::Islands;
        for i in [Isle::Tabs, Isle::Address, Isle::Search, Isle::Buttons] {
            let _ = self.panel(i).glass.bare(bare, Duration::ZERO);
        }
        let was = std::mem::replace(&mut self.st.prefs, cfg.explorer);
        for t in &mut self.st.tabs {
            t.mixed = !self.st.prefs.folders_first;
        }
        if again && was != self.st.prefs {
            self.arrange();
            self.want_peek();
            self.hunt_soon();
        }
        self.close_menu();
        self.all_dirty();
        self.relay = true;
        if accent.is_none() && (!again || !self.st.kept.accent.is_empty()) {
            disk::accent(&self.link, util::cursor(), self.st.kept.wall.clone());
        }
    }
    pub fn scaled(&mut self, dpi: f32) {
        self.dpi = dpi;
        self.look(true);
    }
    pub fn recover(&mut self) {
        if self.gfx.recover() {
            self.look(true);
        }
    }

    pub fn resized(&mut self, w: i32, h: i32, maximised: bool) {
        self.size = (w, h);
        self.st.maximised = maximised;
        self.placed = false;
        self.relay = true;
        self.close_menu();
        self.all_dirty();
    }
    /// The first time the window shows: the islands come up one after the other.
    pub fn enter(&mut self) {
        let time = self.st.motion.popover();
        for (_, p) in self.panels.iter().filter(|p| p.1.glass.visible()) {
            let r = p.glass.target().rect;
            let _ = p.glass.pop_in((r.cx(), r.cy()), time * 2);
        }
    }

    // ---- places ----

    /// Read the current place again.
    fn load(&mut self) {
        self.tickets += 1;
        let ticket = self.tickets;
        let t = &mut self.st.tabs[self.st.now];
        t.ticket = ticket;
        let place = t.place.clone();
        if let Some(p) = place.note() {
            self.open_note(p.into(), ticket);
        } else {
            if let Some(w) = self.early.take() {
                self.watch = w;
            } else {
                self.watch = place.folder().and_then(|p| Watch::new(&self.link, ticket, p));
                let items = place.space().and_then(|n| self.st.shelf.space(n)).map(|s| s.items.clone()).unwrap_or_default();
                disk::list(&self.link, ticket, place, items);
            }
        }
        self.st.clock = util::local_now();
        let title = format!("{} - Smooth File Explorer", self.st.tab().place.title());
        if title != self.title {
            self.title = title.clone();
            self.cmds.push(Cmd::Title(title));
        }
    }
    /// The current tab shows another place now.
    fn arrived(&mut self) {
        self.leave_beside();
        self.save_all();
        // Notes that no tab shows any more are on the disk, or stay.
        let shown: HashSet<PathBuf> = self.st.tabs.iter().filter_map(|t| t.place.note().map(PathBuf::from)).collect();
        self.st.pages.retain(|p, page| shown.contains(p) || page.note.changed());
        let _ = self.files.caret.visual.SetIsVisible(false);
        self.st.pics.borrow_mut().moved_on();
        self.stop_typing();
        self.fresh = true;
        self.load();
        let at = self.st.tab().scroll;
        self.scroll_to(at, None);
        self.want_peek();
        self.hunt_soon();
        self.relay = true;
        self.all_dirty();
    }
    fn go(&mut self, p: Place) {
        if p == self.st.tab().place {
            self.stop_typing();
            return self.load();
        }
        self.way = if self.st.tab().place.parent().as_ref() == Some(&p) { -1.0 } else { 1.0 };
        self.tab_mut().go(p);
        self.arrived();
    }
    /// The buttons on the side of a mouse.
    pub fn travel(&mut self, back: bool) {
        let t = self.tab_mut();
        if if back { t.go_back() } else { t.go_forward() } {
            self.way = if back { -1.0 } else { 1.0 };
            self.arrived();
        }
    }
    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.st.tabs[self.st.now]
    }
    fn open_tab(&mut self, p: Place, show: bool) {
        self.remember_scroll();
        self.st.tabs.insert(self.st.now + 1, Tab { mixed: !self.st.prefs.folders_first, ..Tab::new(p) });
        self.relay = true;
        self.dirty.insert(Isle::Tabs);
        if show {
            self.st.now += 1;
            self.way = 1.0;
            self.arrived();
        }
    }
    fn close_tab(&mut self, i: usize) {
        if self.st.tabs.len() == 1 {
            self.cmds.push(Cmd::Quit);
            return;
        }
        self.remember_scroll();
        self.closed.push(self.st.tabs.remove(i).place);
        self.way = 0.0;
        if i < self.st.now || self.st.now == self.st.tabs.len() {
            self.st.now -= 1;
        }
        self.arrived();
    }
    fn remember_scroll(&mut self) {
        let at = self.files.scroll.target();
        self.tab_mut().scroll = at;
    }
    fn arrange(&mut self) {
        let k = &self.st.kept;
        let (sort, down, hidden) = (k.sort, k.down, k.hidden);
        self.tab_mut().arrange(sort, down, hidden);
        self.relay = true;
        self.dirty.extend([Isle::Files, Isle::Details, Isle::Pill]);
    }

    /// Threads have something to tell.
    pub fn news(&mut self) {
        for m in self.link.take() {
            match m {
                Msg::Listed(ticket, list) => {
                    let k = &self.st.kept;
                    let (sort, down, hidden) = (k.sort, k.down, k.hidden);
                    let now = self.st.now;
                    let Some(i) = self.st.tabs.iter().position(|t| t.ticket == ticket) else { continue };
                    self.st.tabs[i].fill(list, sort, down, hidden);
                    if i != now {
                        continue;
                    }
                    self.relay = true;
                    self.want_peek();
                    self.dirty.extend([Isle::Files, Isle::Details, Isle::Pill]);
                    if let Some(p) = self.name_new.take() {
                        self.start_name(p);
                    }
                    if std::mem::take(&mut self.show) {
                        if let Some(f) = self.st.tab().focus {
                            // The new number of rows counts, not the old one.
                            self.lay();
                            self.reveal(f, None);
                        }
                    }
                    if std::mem::take(&mut self.fresh) {
                        let (time, by) = (self.st.motion.content_in(), std::mem::take(&mut self.way) * 26.0 * self.k);
                        let on = quick(self.st.motion.follow());
                        for v in [self.files.scroller.cast::<Visual>(), self.files.none.visual.cast()].into_iter().flatten() {
                            let _ = fade(&v, Some(0.0), 1.0, time, Duration::ZERO);
                            let _ = go(&v, h!("Offset.X"), Some(by), 0.0, on, Duration::ZERO);
                        }
                        if let Some(f) = self.st.tab().focus {
                            self.reveal(f, None);
                        }
                    }
                }
                Msg::Found(no, v, last) => self.found(no, v, last),
                Msg::Pool(no, v) => self.pool(no, v),
                Msg::Picture(key, made) => {
                    let b = made.map(|p| Bitmap::new(p.w, p.h, p.bgra));
                    self.st.pics.borrow_mut().put(key.clone(), b);
                    // Only what was painted without it is painted again.
                    for t in self.files.tiles.values_mut().filter(|t| t.missed.contains(&key)) {
                        t.stale = true;
                    }
                    self.dirty.extend(self.panels.iter().filter(|p| p.1.missed.contains(&key)).map(|p| p.0));
                }
                Msg::Drives(d) => {
                    self.st.drives = d;
                    self.dirty.insert(Isle::Side);
                }
                Msg::Accent(c, from) => {
                    self.st.kept.wall = from;
                    if let Some(c) = c.filter(|c| c.hex() != self.st.kept.accent) {
                        self.st.kept.accent = c.hex();
                        self.look(true);
                    }
                }
                Msg::Done(o) => self.done(o),
                Msg::Player(path, made) => self.player_came(path, made),
                Msg::Peek(path, modified, seen) => {
                    let Some(k) = self.st.peek.as_mut().filter(|k| k.path == path && k.modified == modified) else { continue };
                    // More than a glance is what opening it is for.
                    const LINES: usize = 140;
                    let first = k.body.is_none();
                    let note = is_note(&path);
                    match seen {
                        Ok(Seen::Text(t, _)) if note => {
                            let mut n = Note::new(&t);
                            k.cut = n.lines.len() > LINES;
                            n.lines.truncate(LINES);
                            k.body = Some(Ok(Body::Note(Page::beside(n))));
                        }
                        Ok(Seen::Text(t, more)) => {
                            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                            k.body = Some(Ok(Body::Code(Code::new(t, ext, more))));
                        }
                        Ok(Seen::Sheet(p, of)) => {
                            let b = Bitmap::new(p.w, p.h, p.bgra);
                            match &mut k.body {
                                Some(Ok(Body::Sheets(v, _))) if !k.stale => v.push(b),
                                body => *body = Some(Ok(Body::Sheets(vec![b], of))),
                            }
                        }
                        Err(e) => k.body = Some(Err(e)),
                    }
                    k.stale = false;
                    self.dirty.insert(Isle::Details);
                    if first {
                        self.fade_details();
                    }
                    let root = vault::root(&path);
                    if note && self.st.vault.root != root {
                        disk::vault(&self.link, root);
                    }
                }
                Msg::Vault(v) => {
                    self.st.vault = v;
                    self.redo = true;
                    self.dirty.insert(Isle::Details);
                }
                Msg::Changed(ticket) => {
                    if self.st.tab().ticket == ticket {
                        self.load();
                    }
                }
            }
        }
    }

    // ---- scrolling ----

    fn view(&self) -> Rect {
        let (r, head) = (self.panel(Isle::Files).at, self.st.head());
        rect(r.x, r.y + head, r.w, (r.h - head).max(0.0))
    }
    fn limit(&self) -> f32 {
        let v = self.view();
        if let Some(p) = self.st.page() {
            return (p.high + TAIL - v.h).max(0.0);
        }
        let tail = if self.st.tab().sel.is_empty() { 12.0 } else { TAIL };
        (self.st.grid(v.w).height() + tail - v.h).max(0.0)
    }
    fn scroll_to(&mut self, y: f32, on: Option<Spring>) {
        let y = (y.clamp(0.0, self.limit()) * self.k).round() / self.k;
        if y == self.files.scroll.target() && on.is_some() {
            return;
        }
        // Everything on the way is painted, so of a long way only the end is travelled.
        let (now, far) = (Instant::now(), self.view().h * 2.0);
        let way = y - self.files.scroll.value(now);
        let from = (on.is_some() && way.abs() > far).then(|| y - far * way.signum());
        if let Some(f) = from {
            self.files.scroll.go(now, f, None);
        }
        if y != self.files.scroll.target() && self.is_naming() {
            self.stop_typing();
        }
        self.files.scroll.go(now, y, on);
        let _ = go(&self.files.scroller, h!("Offset.Y"), from.map(|f| -f * self.k), -y * self.k, on, Duration::ZERO);
        let _ = self.files.hover.hide(Duration::ZERO);
        self.place_bar(on);
        // What is under the pointer is something else then.
        self.after(220);
    }
    fn place_bar(&mut self, on: Option<Spring>) {
        let (v, limit) = (self.view(), self.limit());
        if limit <= 1.0 || self.st.tab().shown.is_empty() && self.st.page().is_none() {
            let _ = self.files.bar.hide(self.st.motion.content_out());
            return;
        }
        let r = bar_rect(v.w, v.h, limit, self.files.scroll.target()).scale(self.k);
        let _ = self.files.bar.go(r, r.w / 2.0, on, self.st.motion.content_in());
    }
    /// Bring an item into view.
    fn reveal(&mut self, i: usize, on: Option<Spring>) {
        let v = self.view();
        let r = self.st.grid(v.w).item(i);
        let at = self.files.scroll.target();
        let tail = if self.st.tab().sel.is_empty() { 8.0 } else { TAIL - 6.0 };
        let to = if r.y < at + 4.0 {
            r.y - 4.0
        } else if r.bottom() > at + v.h - tail {
            r.bottom() - v.h + tail
        } else {
            return;
        };
        self.scroll_to(to, on);
    }
    pub fn wheel(&mut self, x: i32, y: i32, by: f32, m: Mods) {
        let (x, y) = self.units(x, y);
        self.close_menu();
        let over = [Isle::Side, Isle::Details].into_iter().find(|i| self.panel(*i).glass.visible() && self.panel(*i).at.contains(x, y));
        self.hide_tip();
        if let Some(i) = over.filter(|i| *i == Isle::Side || self.panel(*i).room() > 0.0) {
            if self.naming_space.is_some() {
                self.stop_typing();
            }
            let on = quick(self.st.motion.follow());
            self.pan(i, self.panel(i).scroll.target() - by * 90.0, on);
        } else if m.ctrl {
            self.zoom(by.signum());
        } else {
            let on = quick(self.st.motion.follow());
            self.scroll_to(self.files.scroll.target() - by * 110.0, on);
        }
    }
    fn zoom(&mut self, by: f32) {
        let k = &mut self.st.kept;
        if !k.grid {
            k.grid = by > 0.0;
        } else if by < 0.0 && k.icon <= 48.0 {
            k.grid = false;
        } else {
            k.icon = (k.icon + 24.0 * by).clamp(48.0, 192.0);
        }
        self.dirty.insert(Isle::Files);
        self.relay = true;
        if let Some(f) = self.st.tab().focus {
            self.reveal(f, None);
        }
    }

    // ---- painting ----

    /// Bring the screen up to date with everything that happened.
    pub fn flush(&mut self) {
        if self.size.0 < 1 {
            return;
        }
        if self.relay {
            self.relay = false;
            self.lay();
        }
        let dirty = std::mem::take(&mut self.dirty);
        for i in &dirty {
            if self.panel(*i).glass.visible() {
                let _ = self.paint(*i);
            }
        }
        let _ = self.paint_files();
        // Not at every step of a hand that makes something wider.
        if self.down.is_none() {
            self.keep_view();
        }
    }

    fn lay(&mut self) {
        // Under a hand everything stays under the hand.
        let spring = self.st.motion.panel().filter(|_| self.placed && !matches!(self.down, Some(Down::Grip(..))));
        let n = isles(self.size.0 as f32 / self.k, self.size.1 as f32 / self.k, self.st.tabs.len(), self.st.sides(), self.st.prefs.top);
        for (i, r) in [
            (Isle::Top, n.top),
            (Isle::Tabs, Some(n.tabs)),
            (Isle::Address, Some(n.address)),
            (Isle::Search, Some(n.search)),
            (Isle::Buttons, Some(n.buttons)),
            (Isle::Side, n.side),
            (Isle::Files, Some(n.files)),
            (Isle::Details, n.details),
        ] {
            self.settle(i, r, spring);
        }
        self.lay_page();
        if self.st.beside.is_some() {
            if n.details.is_none() {
                self.leave_beside();
            } else {
                self.lay_beside();
                self.place_caret();
            }
        }
        let v = self.view();
        let k = self.k;
        let _ = self.files.clip.SetSize(Vector2 { X: (v.w * k).round(), Y: (v.h * k).round() });
        let _ = self.files.clip.SetOffset(Vector3 { X: 0.0, Y: (self.st.head() * k).round(), Z: 0.0 });
        self.files.tiles.clear();
        self.redo = true;
        let _ = self.files.scroller.Children().and_then(|c| {
            c.RemoveAll()?;
            c.InsertAtTop(&self.files.caret.visual)
        });
        self.scroll_to(self.files.scroll.target(), None);
        self.lay_pill(true);
        self.lay_name();
        if self.st.jump.is_some() {
            self.lay_jump();
        }
        self.placed = true;
    }
    /// The box for a new name lies where the old one is.
    fn lay_name(&mut self) {
        let v = self.view();
        let at = self.naming.as_ref().and_then(|p| (0..self.st.tab().shown.len()).find(|&i| self.st.tab().item(i).is_some_and(|e| e.path == *p)));
        let r = at.zip(self.st.edit.as_ref().filter(|e| e.0 == Field::Name)).map(|(i, (_, t))| {
            let r = self.st.grid(v.w).item(i).offset(v.x, v.y - self.files.scroll.target());
            let w = (self.gfx.shared.measure(&t.text, 14.0, 400, None).0 + 36.0).clamp(if self.st.kept.grid { r.w + 16.0 } else { 260.0 }, 460.0_f32.min(v.w - 16.0));
            let (x, y) = if self.st.kept.grid { (r.cx() - w / 2.0, r.y + self.st.kept.icon + 8.0) } else { (r.x + 30.0, r.cy() - 18.0) };
            rect(x.clamp(v.x + 8.0, v.right() - w - 8.0), y.min(v.bottom() - 44.0), w, 36.0)
        });
        // That of a note is above it.
        let r = r.or_else(|| {
            let (_, t) = self.st.edit.as_ref().filter(|e| e.0 == Field::Name && self.st.page().is_some())?;
            let w = (self.gfx.shared.measure(&t.text, 14.0, 400, None).0 + 36.0).clamp(220.0, 460.0_f32.min(v.w - 220.0).max(221.0));
            Some(rect(v.x + 10.0, v.y - 46.0, w, 36.0))
        });
        // That of a workspace is on the side, or above what is in it.
        let r = r.or_else(|| {
            let old = self.naming_space.as_ref()?;
            let n = self.st.shelf.spaces.iter().position(|s| s.name == *old)?;
            let side = self.panel(Isle::Side);
            match self.rows.iter().find(|r| r.1 == Row::Space(n)).filter(|_| side.glass.visible()) {
                Some((r, _)) => Some(rect(side.at.x + r.x + 30.0, side.at.y + r.y - side.scroll.target(), r.w - 26.0, 36.0)),
                None => Some(rect(v.x + 10.0, self.panel(Isle::Files).at.y + 10.0, 260.0_f32.min(v.w - 20.0), 36.0)),
            }
        });
        let on = quick(self.st.motion.follow());
        self.settle(Isle::Name, r, on);
    }
    fn lay_note(&mut self) {
        let v = self.view();
        let sh = self.gfx.shared.clone();
        let above = if self.st.tab().sel.is_empty() && !self.st.writing() { 14.0 } else { 14.0 + PILL_HEIGHT + 10.0 };
        let r = self.st.note.as_ref().map(|n| {
            let w = note_width(n, |s, size, weight| sh.measure(s, size, weight, None).0).min(v.w - 24.0);
            rect(v.cx() - w / 2.0, v.bottom() - NOTE_HEIGHT - above, w, NOTE_HEIGHT)
        });
        let on = self.st.motion.panel();
        self.settle(Isle::Note, r, on);
        self.dirty.insert(Isle::Note);
    }
    /// Say something for a moment.
    fn say(&mut self, text: String, undo: bool) {
        const LONG: Duration = Duration::from_secs(7);
        self.st.note = Some((text, undo));
        self.note_end = Instant::now() + LONG;
        self.after(LONG.as_millis() as u32);
        self.lay_note();
    }
    /// The pill with what can be done to the selection. It floats over the files.
    fn lay_pill(&mut self, moved: bool) {
        let v = self.view();
        let sh = self.gfx.shared.clone();
        let wide = |words| pill_width(&self.st, words, |s, size, weight| sh.measure(s, size, weight, None).0);
        let (full, short) = (wide(true), wide(false));
        self.pill_words = full < v.w - 24.0;
        let w = if self.pill_words { full } else { short };
        let r = rect(v.cx() - w / 2.0, v.bottom() - PILL_HEIGHT - 14.0, w, PILL_HEIGHT);
        let on = self.st.motion.panel().filter(|_| !moved && self.panel(Isle::Pill).glass.visible());
        let want = !self.st.tab().sel.is_empty() || self.st.writing();
        self.settle(Isle::Pill, want.then_some(r), on);
        self.lay_note();
    }
    fn settle(&mut self, i: Isle, r: Option<Rect>, on: Option<Spring>) {
        let (k, round, motion, flat) = (self.k, self.round, self.st.motion, i == Isle::Top && self.st.prefs.top == Top::Edge);
        let p = self.panel_mut(i);
        let Some(r) = r else {
            if p.glass.visible() {
                let _ = p.glass.pop_out(motion.content_out());
                p.spots.clear();
                self.after(200);
            }
            return;
        };
        let px = rect((r.x * k).round(), (r.y * k).round(), (r.w * k).round(), (r.h * k).round());
        let shown = p.glass.visible();
        let resized = p.at.w != r.w || p.at.h != r.h;
        p.at = r;
        let radius = if flat {
            0.0
        } else if matches!(i, Isle::Top | Isle::Tabs | Isle::Address | Isle::Search | Isle::Buttons | Isle::Pill | Isle::Note) {
            r.h / 2.0
        } else if matches!(i, Isle::Name | Isle::Tip) {
            12.0
        } else {
            22.0
        };
        let _ = p.glass.move_to(Shape { rect: px, radius: radius * round * k }, on.filter(|_| shown));
        if !shown {
            let low = if matches!(i, Isle::Pill | Isle::Note) { px.bottom() } else { px.cy() };
            let _ = p.glass.pop_in((px.cx(), low), motion.popover());
        }
        if !shown || resized {
            self.dirty.insert(i);
        }
    }

    fn paint(&mut self, i: Isle) -> Result<()> {
        let at = self.panel(i).at;
        let (mut spots, mut caret, mut high) = (vec![], None, 0.0);
        let words = self.pill_words;
        let mut text_x = 0.0;
        if i == Isle::Details {
            self.lay_peek();
        }
        let items = self.menu.as_ref().map(|m| &m.items[..]).unwrap_or_default();
        let long = matches!(i, Isle::Side | Isle::Details);
        let h = if i == Isle::Files { self.st.head() } else { at.h.max(self.panel(i).high) };
        let (mut rows, mut mark) = (vec![], None);
        self.panel(i).layer.paint(at.w, h, self.k, |p| {
            let mut b = Board::new(p, &self.st);
            match i {
                Isle::Top => {}
                Isle::Tabs => b.tabs(),
                Isle::Address => b.address(),
                Isle::Search => b.search(),
                Isle::Buttons => b.buttons(),
                Isle::Side => high = b.side(),
                Isle::Files => b.head(),
                Isle::Details => high = b.details(),
                Isle::Tip => b.tip(),
                Isle::Pill => b.pill(words),
                Isle::Note => b.note(),
                Isle::Name => b.name(),
                Isle::Jump => b.jump(),
                Isle::Menu => b.menu(items),
            }
            (spots, caret, text_x) = (b.spots, b.caret, b.text_x);
            (rows, mark) = (b.rows, b.mark);
        })?;
        if long && self.panel(i).high != high {
            self.panel_mut(i).high = high;
            if at.h.max(high) != h {
                return self.paint(i);
            }
        }
        let missed = self.st.pics.borrow_mut().missed.drain(..).collect();
        self.panel_mut(i).missed = missed;
        self.panel_mut(i).spots = spots;
        if i == Isle::Side {
            self.rows = rows;
        }
        if i == Isle::Details {
            self.place_film();
        }
        if long {
            self.fit(i)?;
        }
        if matches!(i, Isle::Side | Isle::Tabs) {
            let on = self.st.motion.follow().filter(|_| self.st.lift.is_none());
            let (p, time) = (self.panel(i), self.st.motion.content_in());
            match mark {
                Some((r, q, col)) => {
                    p.mark.color(&self.gfx, col)?;
                    p.mark.go(r.scale(self.k), q * self.k, on, time)?;
                }
                None => p.mark.hide(time)?,
            }
        }
        if matches!(
            (i, &self.st.edit),
            (Isle::Address, Some((Field::Address, _))) | (Isle::Search, Some((Field::Search, _))) | (Isle::Name, Some((Field::Name, _))) | (Isle::Jump, Some((Field::Jump, _)))
        ) {
            self.text_x = text_x;
            if let Some(c) = caret {
                self.caret.visual.SetIsVisible(true)?;
                self.caret.visual.SetBrush(&self.gfx.compositor.CreateColorBrushWithColor(smooth_compose::glass::ui_color(self.st.pal.accent))?)?;
                self.caret.place(c.offset(at.x, at.y).scale(self.k))?;
            }
        }
        Ok(())
    }

    /// Paint the strips of files that can be seen now or on the way to where they are going.
    fn paint_files(&mut self) -> Result<()> {
        let all = std::mem::take(&mut self.redo);
        let v = self.view();
        let paper = self.st.page().map(|p| p.high);
        let empty = self.st.tab().shown.is_empty() && paper.is_none();
        if self.files.empty.replace(empty) != Some(empty) {
            self.files.none.visual.SetIsVisible(empty)?;
        }
        if empty {
            if all {
                self.files.none.paint(v.w, v.h, self.k, |p| Board::new(p, &self.st).nothing())?;
            }
            return Ok(());
        }
        if all {
            self.files.tiles.values_mut().for_each(|t| t.stale = true);
        }
        let grid = self.st.grid(v.w);
        let total = paper.unwrap_or(grid.height());
        let (now, to) = (self.files.scroll.value(Instant::now()), self.files.scroll.target());
        let (top, bottom) = (now.min(to).max(0.0), (now.max(to) + v.h).min(total));
        let strip = (TILE * self.k).round();
        let high = strip / self.k;
        let (first, last) = ((top / high) as usize, ((bottom - 0.01).max(0.0) / high) as usize);
        // A note grows while it is written, so its end always fades.
        let end = if paper.is_some() { 1e6 } else { total + TAIL };
        let kids = self.files.scroller.Children()?;
        // A neighbour on each side stays; it is often needed next.
        let far: Vec<usize> = self.files.tiles.keys().copied().filter(|i| i + 1 < first || *i > last + 1).collect();
        for i in far {
            if let Some(t) = self.files.tiles.remove(&i) {
                kids.Remove(&t.layer.visual)?;
            }
        }
        for i in first..=last {
            let y = i as f32 * high;
            if !self.files.tiles.contains_key(&i) {
                self.files.tiles.insert(i, Strip { layer: self.gfx.layer()?, missed: HashSet::new(), stale: true });
            }
            let Some(t) = self.files.tiles.get_mut(&i).filter(|t| t.stale || t.layer.stale()) else { continue };
            t.layer.paint(v.w, high.min((total - y).max(1.0)), self.k, |p| {
                let mut b = Board::new(p, &self.st);
                if paper.is_some() {
                    b.page(y, y + high)
                } else {
                    b.items(&grid, y, y + high)
                }
            })?;
            t.missed = self.st.pics.borrow_mut().missed.drain(..).collect();
            t.stale = false;
            if t.layer.visual.Parent().is_err() {
                t.layer.visual.SetOffset(Vector3 { X: 0.0, Y: i as f32 * strip, Z: 0.0 })?;
                soft_edges(&self.gfx, &t.layer, &self.files.scroller.cast()?, i as f32 * strip, (v.h * self.k).round(), end * self.k, 18.0 * self.k)?;
                kids.InsertAtBottom(&t.layer.visual)?;
            }
        }
        Ok(())
    }

    /// Time went by.
    pub fn tick(&mut self) {
        let now = Instant::now();
        self.due.retain(|t| *t > now);
        if self.save.is_some_and(|t| now >= t) {
            self.save_all();
        }
        if self.hunt_at.is_some_and(|t| now >= t) {
            self.hunt();
        }
        if self.ask_at.is_some_and(|t| now >= t) {
            self.ask();
        }
        self.follow_film();
        if self.st.note.is_some() && now >= self.note_end {
            self.st.note = None;
            self.lay_note();
        }
        if !self.st.slides.is_empty() {
            self.dirty.extend(self.st.slides.iter().map(|s| s.isle));
            self.st.slides.retain(|s| s.since.elapsed() < SLIDE);
            self.after(8);
        }
        if let Some((_, i, n)) = self.tip.filter(|t| now >= t.0) {
            self.tip = None;
            if self.st.hover == Some((i, n)) && self.down.is_none() && self.menu.is_none() && self.held.is_none() {
                self.show_tip(i, n);
            }
        }
        let mut again = false;
        for (_, p) in &self.panels {
            again |= p.glass.tick(now).is_ok_and(|t| t.is_some());
        }
        let root = &self.root;
        self.leaving.retain(|(end, p)| {
            if now >= *end {
                let _ = root.Children().and_then(|c| c.Remove(&p.glass.root));
            }
            now < *end
        });
        if again || !self.leaving.is_empty() {
            self.after(100);
        }
        self.hold(now);
        self.wake();
        if let Some((x, y)) = self.mouse.filter(|_| self.down.is_none()) {
            self.point_at(x, y);
        }
    }

    // ---- the mouse ----

    fn units(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.k, y as f32 / self.k)
    }
    /// The topmost island with something at this place, and which of its spots.
    fn island(&self, x: f32, y: f32) -> Option<(Isle, Option<usize>)> {
        let menu = self.menu.as_ref().map(|m| (Isle::Menu, &m.panel));
        let all = menu.into_iter().chain(self.panels.iter().rev().map(|p| (p.0, &p.1)));
        all.filter(|p| p.0 != Isle::Tip && p.1.glass.visible() && p.1.at.contains(x, y))
            .map(|(i, p)| {
                let (x, y) = p.inside(x, y);
                (i, p.spot_at(x, y))
            })
            .next()
    }
    pub fn under(&self, x: i32, y: i32) -> Hit {
        let (x, y) = self.units(x, y);
        if self.menu.is_some() || self.down.is_some() {
            return Hit::Client;
        }
        if self.grip_at(x, y).is_some() {
            return Hit::Client;
        }
        match self.island(x, y) {
            None | Some((Isle::Top | Isle::Tabs | Isle::Address | Isle::Search | Isle::Buttons, None)) => Hit::Caption,
            Some((i, Some(n))) if self.panel(i).spots[n].act == Act::Maximise => Hit::Maximise,
            _ => Hit::Client,
        }
    }
    /// The file at a place in the window.
    fn file_at(&self, x: f32, y: f32) -> Option<usize> {
        let v = self.view();
        if !v.contains(x, y) {
            return None;
        }
        let (fx, fy) = self.in_files(x, y);
        let grid = self.st.grid(v.w);
        grid.at(fx, fy).filter(|&i| grid.item(i).inset(if self.st.kept.grid { 5.0 } else { 0.0 }, if self.st.kept.grid { 4.0 } else { 0.0 }).contains(fx, fy))
    }
    fn in_files(&self, x: f32, y: f32) -> (f32, f32) {
        let v = self.view();
        (x - v.x, y - v.y + self.files.scroll.value(Instant::now()))
    }

    pub fn moved(&mut self, x: i32, y: i32, m: Mods) {
        let (x, y) = self.units(x, y);
        if self.mouse.replace((x, y)) == Some((x, y)) {
            return;
        }
        match self.down.take() {
            None => self.point_at(x, y),
            Some(Down::Spot(i, n)) => {
                let far = (x - self.pressed.0).abs().max((y - self.pressed.1).abs()) > 6.0;
                if !far || !self.pick_up(i, n) {
                    self.down = Some(Down::Spot(i, n));
                }
            }
            Some(Down::Grip(i, by)) => {
                self.widen(i, x - by);
                self.down = Some(Down::Grip(i, by));
            }
            Some(Down::Row(i, grab)) => self.carry(i, grab, x, y),
            Some(Down::Item(f, from, late)) => {
                // A hand is never quite still.
                if (x - from.0).abs().max((y - from.1).abs()) < 5.0 {
                    self.down = Some(Down::Item(f, from, late));
                    return;
                }
                self.cmds.push(Cmd::Capture(false));
                let sel = self.st.tab().selected();
                // Drives stay where they are.
                if self.st.tab().sel.contains(&f) && sel.iter().all(|e| e.space.is_none()) {
                    let loose = sel.iter().all(|e| self.st.loose(e));
                    self.cmds.push(Cmd::Drag(self.paths(), loose));
                }
            }
            Some(Down::Text(f)) => {
                self.caret_to(f, x, true);
                self.down = Some(Down::Text(f));
            }
            Some(Down::Page) if self.st.beside.is_some() => {
                self.select_beside(x, y);
                self.down = Some(Down::Page);
            }
            Some(Down::Page) => {
                let v = self.view();
                let past = (y - v.bottom()).max(0.0) + (y - v.y).min(0.0);
                if past != 0.0 {
                    self.scroll_to(self.files.scroll.target() + past.clamp(-40.0, 40.0), None);
                }
                if let Some(On::Text(p) | On::Link(_, p)) = self.on_page(x, y.clamp(v.y, v.bottom())) {
                    self.write(|page| page.note.place(p, true));
                }
                self.down = Some(Down::Page);
            }
            Some(Down::Bar(grip)) => {
                let (v, limit) = (self.view(), self.limit());
                let bar = bar_rect(v.w, v.h, limit, 0.0);
                self.scroll_to((y - v.y - grip - bar.y) / (v.h - 12.0 - bar.h).max(1.0) * limit, None);
                self.down = Some(Down::Bar(grip));
            }
            Some(Down::Band(from, was)) => {
                let v = self.view();
                // Beyond the edge the files come along.
                let past = (y - v.bottom()).max(0.0) + (y - v.y).min(0.0);
                if past != 0.0 {
                    self.scroll_to(self.files.scroll.target() + past.clamp(-40.0, 40.0), None);
                }
                let to = self.in_files(x.clamp(v.x, v.right()), y.clamp(v.y, v.bottom()));
                let r = rect(from.0.min(to.0), from.1.min(to.1), (from.0 - to.0).abs(), (from.1 - to.1).abs());
                let mut sel = self.st.grid(v.w).within(r);
                if m.ctrl {
                    sel = sel.symmetric_difference(&was).copied().collect();
                }
                let scroll = self.files.scroll.target();
                let shown = rect(r.x, r.y - scroll, r.w.max(1.0), r.h.max(1.0)).scale(self.k);
                let _ = self.files.band.go(shown, 6.0 * self.k, None, Duration::ZERO);
                if self.st.tab().sel != sel {
                    self.tab_mut().sel = sel;
                    self.chosen();
                }
                self.down = Some(Down::Band(from, was));
            }
        }
    }
    /// Light up what is under the pointer.
    fn point_at(&mut self, x: f32, y: f32) {
        let on = quick(self.st.motion.follow());
        let time = self.st.motion.content_out();
        let k = self.k;
        let grip = self.grip_at(x, y).filter(|_| self.menu.is_none() && self.held.is_none());
        self.show_grip(grip, false);
        let hit = self.island(x, y).filter(|_| grip.is_none());
        let spot = hit.and_then(|(i, n)| Some((i, n?)));
        self.pointer = match spot {
            _ if grip.is_some() => Pointer::Wide,
            Some((i, n)) if matches!(self.panel(i).spots[n].act, Act::Edit(_)) => Pointer::Text,
            None if matches!(hit, Some((Isle::Details, _))) => match self.on_peek(x, y) {
                Some(On::Link(..) | On::Task(_)) => Pointer::Hand,
                Some(On::Text(_)) => Pointer::Text,
                None => Pointer::Arrow,
            },
            _ => Pointer::Arrow,
        };
        if self.st.hover != spot {
            let was = std::mem::replace(&mut self.st.hover, spot);
            // One button after the other says what it does without waiting again.
            let soon = self.st.tip.is_some();
            self.hide_tip();
            if let Some((i, n)) = spot.filter(|_| self.held.is_none()) {
                let slow = matches!(self.panel(i).spots[n].act, Act::Go(_) | Act::Show(_) | Act::Kept(..) | Act::Tab(_));
                let wait = Duration::from_millis(if slow {
                    1100
                } else if soon {
                    60
                } else {
                    600
                });
                self.tip = Some((Instant::now() + wait, i, n));
                self.after(wait.as_millis() as u32 + 1);
            }
            if let Some((i, _)) = was.filter(|w| spot.is_none_or(|s| s.0 != w.0)) {
                let _ = self.panel(i).hover.hide(time);
            }
            if let Some((i, n)) = spot {
                let p = self.panel(i);
                let s = &p.spots[n];
                let red = s.act == Act::Quit;
                let _ = p.hover.color(&self.gfx, if red { self.st.pal.bad.alpha(0.55) } else { self.st.pal.glow });
                let _ = if s.glow > 0.0 { p.hover.go(s.r.scale(k), s.glow * k, on, time) } else { p.hover.hide(time) };
            }
            if [was, spot].iter().flatten().any(|s| s.0 == Isle::Tabs) {
                self.dirty.insert(Isle::Tabs);
            }
        }
        if matches!(hit, Some((Isle::Files, None))) && self.view().contains(x, y) {
            let read = !self.st.writing();
            self.pointer = match self.on_page(x, y) {
                Some(On::Text(_)) => Pointer::Text,
                Some(On::Link(..)) if !read => Pointer::Text,
                Some(On::Link(..) | On::Task(_)) => Pointer::Hand,
                None => Pointer::Arrow,
            };
        }
        let file = if matches!(hit, Some((Isle::Files, None))) { self.file_at(x, y) } else { None };
        let f = &self.files;
        let _ = match file {
            Some(i) => {
                let r = self.st.grid(self.view().w).item(i).offset(0.0, -f.scroll.target());
                let (r, q) = if self.st.kept.grid { (r.inset(4.0, 3.0), 14.0) } else { (r.inset(0.0, 1.0), 10.0) };
                f.hover.go(r.scale(k), q * k, on, time)
            }
            None => f.hover.hide(time),
        };
    }
    pub fn left(&mut self) {
        self.mouse = None;
        if self.down.is_none() {
            self.point_at(-1e4, -1e4);
        }
    }
    /// The frame of the window was pressed.
    pub fn elsewhere(&mut self) {
        self.hide_tip();
        self.close_menu();
        self.leave_typing();
    }

    pub fn press(&mut self, x: i32, y: i32, m: Mods, twice: bool) {
        let (x, y) = self.units(x, y);
        let hit = self.island(x, y);
        if self.menu.is_some() && !matches!(hit, Some((Isle::Menu, _))) {
            return self.close_menu();
        }
        self.pressed = (x, y);
        self.plain = !m.ctrl && !m.shift;
        self.hide_tip();
        if let Some(i) = self.grip_at(x, y) {
            self.leave_typing();
            if twice {
                *self.width(i) = 0.0;
                self.relay = true;
                return self.all_dirty();
            }
            let at = self.panel(i).at;
            self.down = Some(Down::Grip(i, x - if i == Isle::Side { at.right() } else { at.x }));
            self.show_grip(Some(i), true);
            return self.cmds.push(Cmd::Capture(true));
        }
        let Some((i, spot)) = hit else { return };
        if !matches!(i, Isle::Details | Isle::Menu | Isle::Note | Isle::Buttons) {
            self.leave_beside();
        }
        let field = spot.and_then(|n| if let Act::Edit(f) = self.panel(i).spots[n].act { Some(f) } else { None });
        if field.is_none() && i != Isle::Jump {
            self.leave_typing();
        }
        self.cmds.push(Cmd::Capture(true));
        if let Some(f) = field {
            if matches!(&self.st.edit, Some((now, _)) if *now == f) {
                if twice {
                    self.edit(|t| t.select_all());
                } else {
                    self.caret_to(f, x, m.shift);
                    self.down = Some(Down::Text(f));
                }
            } else {
                self.start_typing(f);
            }
            return;
        }
        if let Some(n) = spot {
            let _ = self.panel(i).hover.squeeze(2.0 * self.k, self.st.motion.feedback());
            self.down = Some(Down::Spot(i, n));
            if let Act::Show(p) | Act::Kept(_, p) = &self.panel(i).spots[n].act {
                if twice {
                    let p = p.clone();
                    self.down = None;
                    self.open(p);
                }
            }
            return;
        }
        if i == Isle::Details {
            return if self.st.beside.is_some() { self.press_beside(x, y, m, twice) } else { self.press_peek(x, y, twice) };
        }
        if i != Isle::Files {
            return;
        }
        let v = self.view();
        let limit = self.limit();
        if limit > 1.0 && x > v.right() - 14.0 && y > v.y {
            let bar = bar_rect(v.w, v.h, limit, self.files.scroll.target()).offset(v.x, v.y);
            let grip = if y >= bar.y && y < bar.bottom() { y - bar.y } else { bar.h / 2.0 };
            self.down = Some(Down::Bar(grip));
            self.mouse = None;
            return self.moved((x * self.k) as i32, (y * self.k) as i32, m);
        }
        if self.st.page().is_some() {
            if v.contains(x, y) {
                self.press_page(x, y, m, twice);
            }
            return;
        }
        match self.file_at(x, y) {
            Some(_) if twice && !m.ctrl && !m.shift => {
                // With one click it is open already.
                if !self.st.prefs.single_click {
                    self.act(Act::Open)
                }
            }
            Some(f) => {
                // All that is selected may be about to go somewhere.
                let late = self.st.tab().sel.contains(&f) && !m.shift;
                if !late {
                    self.tab_mut().click(f, m);
                    self.chosen();
                }
                self.down = Some(Down::Item(f, (x, y), late.then_some(m)));
            }
            None if v.contains(x, y) => {
                let was = if m.ctrl { self.st.tab().sel.clone() } else { BTreeSet::new() };
                if self.st.tab().sel != was {
                    self.tab_mut().sel = was.clone();
                    self.chosen();
                }
                self.down = Some(Down::Band(self.in_files(x, y), was));
            }
            None => {}
        }
    }
    pub fn release(&mut self, x: i32, y: i32) {
        let at = self.units(x, y);
        let down = self.down.take();
        self.cmds.push(Cmd::Capture(false));
        match down {
            Some(Down::Spot(i, n)) => {
                let _ = self.panel(i).hover.squeeze(0.0, self.st.motion.feedback());
                let still = self.island(at.0, at.1) == Some((i, Some(n)));
                if let Some(act) = self.panel(i).spots.get(n).filter(|_| still).map(|s| s.act.clone()) {
                    self.close_menu();
                    self.act(act);
                }
            }
            Some(Down::Item(f, _, late)) if self.st.tab().item(f).is_some() => {
                if let Some(m) = late {
                    self.tab_mut().click(f, m);
                    self.chosen();
                }
                if self.st.prefs.single_click && self.plain {
                    self.act(Act::Open);
                }
            }
            Some(Down::Band(..)) => _ = self.files.band.hide(self.st.motion.content_out()),
            Some(Down::Grip(..)) => self.show_grip(None, false),
            Some(Down::Row(..)) => self.put_down(),
            _ => {}
        }
        if let Some((x, y)) = self.mouse {
            self.point_at(x, y);
        }
    }
    pub fn lost(&mut self) {
        match self.down.take() {
            Some(Down::Band(..)) => _ = self.files.band.hide(Duration::ZERO),
            Some(Down::Grip(..)) => self.show_grip(None, false),
            Some(Down::Row(..)) => self.put_down(),
            _ => {}
        }
    }
    pub fn middle(&mut self, x: i32, y: i32) {
        let (x, y) = self.units(x, y);
        let place = match self.island(x, y) {
            Some((Isle::Files, None)) => self.file_at(x, y).and_then(|i| self.st.tab().item(i)).filter(|e| e.dir).map(|e| Place::Folder(e.path.clone())),
            Some((i, Some(n))) => match self.panel(i).spots[n].act.clone() {
                Act::Tab(t) | Act::CloseTab(t) => return self.close_tab(t),
                Act::Go(p) => Some(p),
                _ => None,
            },
            _ => None,
        };
        if let Some(p) = place {
            self.open_tab(p, false);
        }
    }

    // ---- files held over the window ----

    pub fn drag_enter(&mut self, files: Vec<PathBuf>) {
        self.elsewhere();
        self.mouse = None;
        let loose = files.iter().all(|f| self.st.loose_path(f));
        self.held = Some(Held { files, loose, at: (0.0, 0.0), aim: None, tab: None });
    }
    /// What files would go into at a place in the window.
    fn aim_at(&self, x: f32, y: f32) -> Option<Aim> {
        let place = match self.island(x, y)? {
            (Isle::Side, _) => {
                let (r, row) = self.row_at(x, y)?;
                let y = self.panel(Isle::Side).inside(x, y).1;
                let into = |t: &Thing| t.dir.then(|| Aim::Folder(t.path.clone()));
                return match row {
                    Row::Pins => Some(Aim::Pin(0)),
                    // Between two pins is a place for another one.
                    Row::Pin(n) if y < r.y + 9.0 => Some(Aim::Pin(n)),
                    Row::Pin(n) if y > r.bottom() - 9.0 => Some(Aim::Pin(n + 1)),
                    Row::Pin(n) => into(self.st.pins().get(n)?).or(Some(Aim::Pin(n + 1))),
                    Row::Spaces => Some(Aim::NewSpace),
                    Row::Space(n) => Some(Aim::Space(self.st.shelf.spaces.get(n)?.name.clone())),
                    Row::Kept(n, m) => {
                        let s = self.st.shelf.spaces.get(n)?;
                        into(s.items.get(m)?).or(Some(Aim::Space(s.name.clone())))
                    }
                    Row::Drive(n) => Some(Aim::Folder(self.st.drives.get(n)?.path.clone())),
                };
            }
            (Isle::Files, None) => match self.file_at(x, y).and_then(|i| self.st.tab().item(i)) {
                Some(e) if e.dir => return Some(Aim::Folder(e.path.clone())),
                _ => self.st.tab().place.clone(),
            },
            (i, Some(n)) => match &self.panel(i).spots[n].act {
                Act::Tab(t) | Act::CloseTab(t) => self.st.tabs.get(*t)?.place.clone(),
                Act::Go(p) => p.clone(),
                Act::Up => self.st.tab().place.parent()?,
                // The last part of the path is where we are.
                Act::Edit(Field::Address) => self.st.tab().place.clone(),
                _ => return None,
            },
            _ => return None,
        };
        match place {
            Place::Folder(p) => Some(Aim::Folder(p)),
            Place::Space(n) => Some(Aim::Space(n)),
            _ => None,
        }
    }
    /// Returns what letting go here would do.
    pub fn drag_over(&mut self, x: i32, y: i32, wish: Wish) -> Option<How> {
        let (x, y) = self.units(x, y);
        let to = self.aim_at(x, y);
        let tab = self.island(x, y).and_then(|(i, n)| match self.panel(i).spots[n?].act {
            Act::Tab(t) | Act::CloseTab(t) => Some(t),
            _ => None,
        });
        let shelf = &self.st.shelf;
        let h = self.held.as_mut()?;
        h.at = (x, y);
        let aim = to.and_then(|t| {
            let how = match &t {
                Aim::Folder(p) => how(&h.files, p, wish, h.loose)?,
                // All of it is in there already.
                Aim::Space(n) if shelf.space(n).is_some_and(|s| h.files.iter().all(|f| s.items.iter().any(|i| ops::same(&i.path, f)))) => return None,
                _ => How::Keep,
            };
            Some((t, how))
        });
        if h.tab.map(|t| t.0) != tab {
            h.tab = tab.map(|t| (t, Instant::now()));
        }
        let new = h.aim != aim;
        h.aim = aim.clone();
        if new {
            let what = count(h.files.len(), "item", "items");
            // Until it is let go.
            const EVER: Duration = Duration::from_secs(86400);
            self.st.note = aim.as_ref().map(|(to, how)| {
                let text = match to {
                    Aim::Folder(p) => format!("{} {what} to {}", if *how == How::Move { "Move" } else { "Copy" }, self.st.called(p)),
                    Aim::Pin(_) => format!("Pin {what} here"),
                    Aim::Space(n) => format!("Add {what} to {n}"),
                    Aim::NewSpace => format!("Start a workspace with {what}"),
                };
                (text, false)
            });
            self.note_end = Instant::now() + EVER;
            self.lay_note();
        }
        self.light();
        self.after(30);
        aim.map(|a| a.1)
    }
    /// Light up what the files would go into.
    fn light(&mut self) {
        let Some(h) = &self.held else { return };
        let ((x, y), good) = (h.at, h.aim.is_some());
        if let Some((Aim::Pin(n), _)) = &h.aim {
            let y = self.rows.iter().find(|r| r.1 == Row::Pins).map_or(0.0, |r| r.0.bottom()) + *n as f32 * PIN_ROW;
            let r = rect(16.0, y - 1.0, self.panel(Isle::Side).at.w - 32.0, 2.5);
            let _ = self.insert.go(r.scale(self.k), 1.2 * self.k, quick(self.st.motion.follow()), self.st.motion.content_out());
            return self.point_at(-1e4, -1e4);
        }
        let _ = self.insert.hide(self.st.motion.content_out());
        let file = good && self.file_at(x, y).and_then(|i| self.st.tab().item(i)).is_none_or(|e| e.dir);
        let was = self.st.hover;
        let on_files = matches!(self.island(x, y), Some((Isle::Files, None)));
        if good && (file || !on_files) {
            self.point_at(x, y);
        } else {
            self.point_at(-1e4, -1e4);
        }
        let strong = self.st.pal.accent.alpha(0.38);
        let _ = self.files.hover.color(&self.gfx, strong);
        if let Some((i, _)) = self.st.hover.filter(|_| self.st.hover != was) {
            let _ = self.panel(i).hover.color(&self.gfx, strong);
        }
    }
    /// Files held still: tabs open, and the list moves along at its ends.
    fn hold(&mut self, now: Instant) {
        const EDGE: f32 = 44.0;
        let Some(h) = &self.held else { return };
        let (x, y) = h.at;
        if let Some((t, _)) = h.tab.filter(|(t, since)| *t != self.st.now && now - *since >= TAB_WAIT) {
            self.act(Act::Tab(t));
        }
        let side = self.panel(Isle::Side);
        if side.at.contains(x, y) && side.glass.visible() {
            let by = (y - side.at.bottom() + EDGE).max(0.0) + (y - side.at.y - EDGE).min(0.0);
            if by != 0.0 && side.room() > 0.0 {
                self.pan(Isle::Side, side.scroll.target() + by * 0.4, None);
                self.light();
            }
        }
        let v = self.view();
        if v.contains(x, y) {
            let by = (y - v.bottom() + EDGE).max(0.0) + (y - v.y - EDGE).min(0.0);
            let to = (self.files.scroll.target() + by * 0.5).clamp(0.0, self.limit());
            if by != 0.0 && to != self.files.scroll.target() {
                self.scroll_to(to, None);
                self.light();
            }
        }
        self.after(30);
    }
    pub fn drag_end(&mut self) {
        if self.held.take().is_none() {
            return;
        }
        self.st.note = None;
        self.lay_note();
        let _ = self.insert.hide(self.st.motion.content_out());
        self.point_at(-1e4, -1e4);
        let _ = self.files.hover.color(&self.gfx, self.st.pal.glow);
    }
    pub fn drag_drop(&mut self) {
        let what = self.held.as_mut().and_then(|h| Some((std::mem::take(&mut h.files), h.aim.take()?)));
        self.drag_end();
        if let Some((from, (to, how))) = what {
            match (to, how) {
                (Aim::Folder(to), How::Move) => self.start(Job::Move { from, to, clip: 0 }),
                (Aim::Folder(to), _) => self.start(Job::Copy { from, to }),
                (to, _) => {
                    self.keep_things(from, to);
                    // Nothing is copied, so nobody has to wait.
                    self.cmds.push(Cmd::LetGo);
                }
            }
        }
    }
    /// Give back what was kept to be fast.
    pub fn calm(&self) {
        self.gfx.trim();
    }
    pub fn idle(&self) -> bool {
        self.busy == 0
    }

    // ---- menus ----

    pub fn context(&mut self, x: i32, y: i32) {
        let (x, y) = self.units(x, y);
        self.close_menu();
        self.leave_typing();
        self.hide_tip();
        self.menu_at = (x, y);
        match self.island(x, y) {
            Some((Isle::Side, _)) => return self.side_menu(x, y),
            Some((Isle::Tabs, Some(n))) => {
                if let Act::Tab(t) | Act::CloseTab(t) = self.panel(Isle::Tabs).spots[n].act {
                    self.tab_menu(t, x, y);
                }
                return;
            }
            Some((Isle::Details, _)) if self.st.beside.is_some() => return self.page_menu(x, y),
            Some((Isle::Files, None)) if self.view().contains(x, y) => {}
            _ => return,
        }
        self.leave_beside();
        if self.st.page().is_some() {
            return self.page_menu(x, y);
        }
        let items = match self.file_at(x, y) {
            Some(i) => {
                if !self.st.tab().sel.contains(&i) {
                    self.tab_mut().click(i, Mods::default());
                    self.chosen();
                }
                let sel = self.st.tab().selected();
                let mut v = vec![item(g::OPEN, "Open", "Enter", Act::Open)];
                if sel.iter().all(|e| e.dir) {
                    v.push(item(g::TAB, "Open in new tab", "Ctrl Enter", Act::OpenInTab));
                }
                if let [e] = sel[..] {
                    if !e.dir && !e.gone {
                        v.push(item(g::MORE, "Open with", "", Act::OpenWith));
                    }
                }
                if self.st.tab().place.space().is_some() || sel[0].found {
                    v.push(item(g::REVEAL, "Show in its folder", "", Act::Show(sel[0].path.clone())));
                }
                v.push(line());
                if let [e] = sel[..] {
                    v.push(self.pin_item(&e.path));
                }
                v.push(item(g::SPACE, "Add to a workspace", "", Act::SpaceMenu));
                if self.st.tab().place.space().is_some() {
                    v.push(item(g::LESS, "Take out of this workspace", "Del", Act::TakeOut));
                }
                v.push(line());
                let loose = sel.iter().all(|e| self.st.loose(e));
                if loose {
                    v.push(item(g::CUT, "Cut", "Ctrl X", Act::Cut));
                }
                v.extend([item(g::COPY, "Copy", "Ctrl C", Act::Copy), item(g::LINK, "Copy as path", "Ctrl Shift C", Act::CopyPath)]);
                let paths: Vec<PathBuf> = sel.iter().map(|e| e.path.clone()).collect();
                if matches!(&paths[..], [p] if !sel[0].dir && pack::stem(p).is_some()) {
                    v.push(item(g::ZIP, "Unpack into a folder", "", Act::Unzip));
                } else if loose && pack::home(&paths).is_some() {
                    v.push(item(g::ZIP, "Pack into a ZIP file", "", Act::Zip));
                }
                v.push(line());
                if loose {
                    if sel.len() == 1 {
                        v.push(item(g::RENAME, "Rename", "F2", Act::Rename));
                    }
                    let key = if self.st.tab().place.space().is_some() { "" } else { "Del" };
                    v.extend([item(g::DELETE, "Delete", key, Act::Delete), line()]);
                }
                v.extend([item(g::REVEAL, "Show in Windows Explorer", "", Act::Reveal), item(g::INFO, "Properties", "Alt Enter", Act::Properties)]);
                v
            }
            None => {
                if !self.st.tab().sel.is_empty() {
                    self.act(Act::Deselect);
                }
                let k = &self.st.kept;
                let other = if k.grid { item(g::LIST, "Show as a list", "Ctrl Shift 6", Act::Grid(false)) } else { item(g::GRID, "Show as icons", "Ctrl Shift 2", Act::Grid(true)) };
                let mut v = vec![];
                if self.st.tab().place.folder().is_some() {
                    v.push(item(g::NEW_FOLDER, "New folder", "Ctrl Shift N", Act::NewFolder));
                    v.push(item(g::NOTE, "New note", "Ctrl N", Act::NewNote));
                    v.push(item(g::NEW_FILE, "New text file", "", Act::NewFile));
                    if clipboard::has_files() {
                        v.push(item(g::PASTE, "Paste", "Ctrl V", Act::Paste));
                    }
                }
                if let Some(p) = self.st.tab().place.folder() {
                    v.push(self.pin_item(p));
                    v.push(item(g::SPACE, "Add to a workspace", "", Act::SpaceMenu));
                }
                if let Some(u) = self.undo.last() {
                    v.push(item(g::UNDO, u.name(), "Ctrl Z", Act::Undo));
                }
                if !v.is_empty() {
                    v.push(line());
                }
                v.extend([item(g::REFRESH, "Refresh", "F5", Act::Refresh), other]);
                v.push(item(if k.hidden { g::CHECK } else { g::EYE }, "Show hidden files", "Ctrl H", Act::Hidden));
                v.push(item(if system::is_default() { g::CHECK } else { ' ' }, "Open all folders here", "", Act::Default));
                v.push(item(g::SETTINGS, "Settings", "Ctrl ,", Act::Settings));
                if self.st.tab().place.folder().is_some() {
                    v.extend([
                        line(),
                        item(g::TERMINAL, "Open in Terminal", "", Act::Terminal),
                        item(g::REVEAL, "Open in Windows Explorer", "", Act::Reveal),
                        item(g::INFO, "Properties", "Alt Enter", Act::Properties),
                    ]);
                }
                v
            }
        };
        self.open_menu(items, x, y);
    }
    fn open_menu(&mut self, items: Vec<Item>, x: f32, y: f32) {
        let sh = self.gfx.shared.clone();
        let (w, h) = menu_size(&items, |s, size, weight| sh.measure(s, size, weight, None).0);
        let (ww, wh) = (self.size.0 as f32 / self.k, self.size.1 as f32 / self.k);
        let r = rect(x.min(ww - w - MARGIN).max(MARGIN), if y + h > wh - MARGIN { (y - h).max(MARGIN) } else { y }, w, h);
        let Ok(mut panel) = Panel::new(&self.gfx, &self.root, &self.lifted, &self.st.pal, true) else { return };
        panel.at = r;
        let px = rect((r.x * self.k).round(), (r.y * self.k).round(), (r.w * self.k).round(), (r.h * self.k).round());
        let _ = panel.glass.move_to(Shape { rect: px, radius: 15.0 * self.round * self.k }, None);
        let _ = panel.glass.pop_in((x * self.k, y * self.k), self.st.motion.popover());
        self.menu = Some(Menu { panel, items, at: None });
        self.dirty.insert(Isle::Menu);
    }
    fn close_menu(&mut self) {
        if let Some(m) = self.menu.take() {
            let time = self.st.motion.content_out();
            let _ = m.panel.glass.pop_out(time);
            self.leaving.push((Instant::now() + time, m.panel));
            self.dirty.remove(&Isle::Menu);
            if matches!(self.st.hover, Some((Isle::Menu, _))) {
                self.st.hover = None;
            }
            self.after(100);
        }
    }

    // ---- doing ----

    /// Something else is selected.
    fn chosen(&mut self) {
        self.redo = true;
        self.dirty.extend([Isle::Details, Isle::Pill]);
        self.want_peek();
        // Not all the time while a frame is drawn around things.
        if !matches!(self.down, Some(Down::Band(..))) {
            self.pan(Isle::Details, 0.0, None);
            self.fade_details();
        }
        self.lay_pill(false);
        self.place_bar(quick(self.st.motion.follow()));
    }
    fn paths(&self) -> Vec<String> {
        let sel = self.st.tab().selected();
        if sel.is_empty() {
            return self.st.tab().place.folder().map(|p| p.to_string_lossy().into_owned()).into_iter().collect();
        }
        sel.iter().map(|e| e.path.to_string_lossy().into_owned()).collect()
    }

    fn act(&mut self, a: Act) {
        if self.st.beside.is_some() {
            if self.act_beside(&a) {
                return;
            }
        } else if self.st.page().is_some() && self.act_page(&a) {
            return;
        }
        match a {
            Act::Beside => self.begin_beside(None),
            Act::NewNote => self.new_note(),
            // Those are about a note, and there is none.
            Act::Read(_) | Act::Around(_) | Act::NoteLink | Act::Task | Act::SelectAll | Act::Line(_) => {}
            Act::Tab(i) => {
                if i != self.st.now && i < self.st.tabs.len() {
                    self.remember_scroll();
                    self.way = if i > self.st.now { 1.0 } else { -1.0 };
                    self.st.now = i;
                    self.arrived();
                }
            }
            Act::CloseTab(i) => self.close_tab(i),
            Act::NewTab => self.open_tab(if self.st.prefs.same_tab { self.st.tab().place.clone() } else { Place::Home }, true),
            Act::Settings => {
                if !smooth_platform::bridge::show_settings() {
                    self.say("The settings are in Smooth, which is not running".into(), false);
                }
            }
            Act::Back => self.travel(true),
            Act::Forward => self.travel(false),
            Act::Up => {
                if let Some(p) = self.st.tab().place.parent() {
                    self.go(p);
                }
            }
            Act::Play => self.play(),
            Act::Seek => self.seek_film(),
            Act::Jump => self.open_jump(),
            Act::JumpTo(i) => self.jump_to(i, false),
            Act::Refresh => {
                self.load();
                self.hunt_soon();
                disk::look_up_drives(&self.link);
            }
            Act::Go(p) => self.go(p),
            Act::Edit(f) => self.start_typing(f),
            Act::ClearSearch => {
                self.stop_typing();
                self.tab_mut().query.clear();
                self.dirty.insert(Isle::Search);
                self.arrange();
                self.hunt_soon();
            }
            Act::Minimise => self.cmds.push(Cmd::Minimise),
            Act::Maximise => self.cmds.push(Cmd::Maximise),
            Act::Quit => self.cmds.push(Cmd::Quit),
            Act::SortMenu => {
                let k = &self.st.kept;
                let arrow = if k.down { g::DOWN } else { g::RISE };
                let items =
                    [("Name", Sort::Name), ("Date modified", Sort::Date), ("Type", Sort::Kind), ("Size", Sort::Size)].map(|(n, s)| item(if k.sort == s { arrow } else { ' ' }, n, "", Act::Sort(s)));
                let p = self.panel(Isle::Files);
                if let Some(s) = p.spots.iter().find(|s| s.act == Act::SortMenu) {
                    let (x, y) = (p.at.x + s.r.x, p.at.y + s.r.bottom() + 4.0);
                    self.open_menu(items.into(), x, y);
                }
            }
            Act::Sort(s) => {
                let k = &mut self.st.kept;
                // Newest and largest first is what one looks for.
                k.down = if k.sort == s { !k.down } else { matches!(s, Sort::Date | Sort::Size) };
                k.sort = s;
                self.arrange();
            }
            Act::Grid(on) => {
                self.st.kept.grid = on;
                self.arrange();
                let _ = fade(&self.files.scroller, Some(0.0), 1.0, self.st.motion.content_in(), Duration::ZERO);
                if let Some(f) = self.st.tab().focus {
                    self.reveal(f, None);
                }
            }
            Act::Details => {
                self.st.kept.details = !self.st.kept.details;
                self.want_peek();
                self.dirty.insert(Isle::Files);
                self.relay = true;
            }
            Act::Hidden => {
                self.st.kept.hidden = !self.st.kept.hidden;
                self.arrange();
            }
            Act::Open => {
                if self.st.tab().selected().iter().any(|e| e.gone) {
                    return self.say("That is not there any more, or its drive is not".into(), false);
                }
                let sel: Vec<(bool, PathBuf)> = self.st.tab().selected().iter().map(|e| (e.dir, e.path.clone())).collect();
                match &sel[..] {
                    [(true, p)] => return self.go(Place::Folder(p.clone())),
                    [(false, p)] if is_note(p) => return self.go(Place::Note(p.clone())),
                    _ => {}
                }
                // Enter on a whole folder of files was hardly meant.
                const MOST: usize = 15;
                for (dir, p) in sel.into_iter().take(MOST) {
                    if dir {
                        self.open_tab(Place::Folder(p), false);
                    } else if is_note(&p) {
                        self.open_tab(Place::Note(p), false);
                    } else {
                        self.cmds.push(Cmd::Open(p.to_string_lossy().into_owned()));
                    }
                }
            }
            Act::OpenInTab => {
                let dirs: Vec<PathBuf> = self.st.tab().selected().iter().filter(|e| e.dir).map(|e| e.path.clone()).collect();
                dirs.into_iter().rev().take(15).for_each(|p| self.open_tab(Place::Folder(p), false));
            }
            Act::Copy => {
                if !self.st.tab().sel.is_empty() {
                    self.cmds.push(Cmd::Files(self.paths(), false));
                    self.say(format!("{} ready to paste", count(self.st.tab().sel.len(), "item", "items")), false);
                }
            }
            Act::Cut => {
                if self.may_change() {
                    self.cmds.push(Cmd::Files(self.paths(), true));
                    self.say(format!("{} ready to move", count(self.st.tab().sel.len(), "item", "items")), false);
                }
            }
            Act::Paste => {
                if let Some(n) = self.st.tab().place.space().map(String::from) {
                    if let Some((from, _)) = clipboard::files(0) {
                        self.keep_things(from.into_iter().map(PathBuf::from).collect(), Aim::Space(n));
                    }
                    return;
                }
                let Some(to) = self.st.tab().place.folder().map(PathBuf::from) else { return };
                if let Some((from, cut)) = clipboard::files(0) {
                    let from = from.into_iter().map(PathBuf::from).collect();
                    self.start(if cut { Job::Move { from, to, clip: clipboard::sequence() } } else { Job::Copy { from, to } });
                }
            }
            Act::Rename => {
                let one = self.st.tab().focus.filter(|f| self.st.tab().sel.contains(f)).and_then(|f| self.st.tab().item(f)).map(|e| e.path.clone());
                if let Some(p) = one.filter(|_| self.may_change()) {
                    self.start_name(p);
                }
            }
            Act::Delete => {
                if self.may_change() {
                    self.start(Job::Delete { paths: self.paths().into_iter().map(PathBuf::from).collect() });
                }
            }
            Act::NewFolder => {
                if let Some(dir) = self.st.tab().place.folder().map(PathBuf::from) {
                    self.start(Job::NewFolder { dir });
                }
            }
            Act::NewFile => {
                if let Some(dir) = self.st.tab().place.folder().map(PathBuf::from) {
                    self.start(Job::NewFile { dir });
                }
            }
            Act::Zip | Act::Unzip => {
                let mut paths: Vec<PathBuf> = self.st.tab().selected().iter().map(|e| e.path.clone()).collect();
                if a == Act::Zip && !paths.is_empty() {
                    self.say("Packing".into(), false);
                    self.start(Job::Zip { paths });
                } else if let Some(path) = paths.pop() {
                    self.say("Unpacking".into(), false);
                    self.start(Job::Unzip { path });
                }
            }
            Act::OpenWith => {
                if let Some(p) = self.paths().into_iter().next() {
                    self.cmds.push(Cmd::OpenWith(p));
                }
            }
            Act::Terminal => {
                if let Some(p) = self.st.tab().place.folder() {
                    if !pack::terminal(&p.to_string_lossy()) {
                        self.say("There is no Terminal on this computer".into(), false);
                    }
                }
            }
            Act::Undo => {
                self.st.note = None;
                self.lay_note();
                match self.undo.pop() {
                    Some(Step::Files(u)) => self.start(Job::Undo(u)),
                    Some(Step::Shelf(was)) => {
                        self.change_shelf(|s, _| *s = was);
                        self.say("Undone".into(), false);
                    }
                    None => {}
                }
            }
            Act::CopyPath => {
                let quoted: Vec<String> = self.paths().iter().map(|p| format!("\"{p}\"")).collect();
                self.cmds.push(Cmd::Clip(Clip::Text(quoted.join("\r\n"))));
            }
            Act::Reveal => {
                if let Some(p) = self.paths().into_iter().next() {
                    self.cmds.push(Cmd::Reveal(p));
                }
            }
            Act::Properties => {
                if let Some(p) = self.paths().into_iter().next() {
                    self.cmds.push(Cmd::Properties(p));
                }
            }
            Act::Default => {
                let on = !system::is_default();
                let text = match system::set_default(on) {
                    Ok(()) if on => "Folders from other programs open here now".into(),
                    Ok(()) => "Folders open in Windows Explorer again".into(),
                    Err(e) => format!("That did not work. {}", e.message()),
                };
                self.say(text, false);
            }
            Act::Deselect => {
                self.tab_mut().sel.clear();
                self.chosen();
            }
            a => self.act_side(a),
        }
    }

    // ---- changing files ----

    fn start(&mut self, job: Job) {
        // What plays cannot be renamed, moved or deleted.
        if !matches!(job, Job::Copy { .. }) {
            self.hush();
        }
        self.busy += 1;
        ops::start(&self.link, self.win, job);
    }
    /// Whether what is selected can go somewhere else. Says so if not.
    fn may_change(&mut self) -> bool {
        let sel = self.st.tab().selected();
        let all = sel.iter().all(|e| self.st.loose(e));
        let any = !sel.is_empty();
        if sel.iter().any(|e| e.gone) {
            self.say("That is not there any more, or its drive is not".into(), false);
        } else if !all {
            self.say("Windows needs this folder where it is".into(), false);
        }
        all && any
    }
    /// What was cut is moved by now, or something else is in the clipboard.
    fn forget_cut(&mut self) {
        if !self.st.cut.is_empty() && clipboard::sequence() != self.cut {
            self.st.cut.clear();
            self.redo = true;
        }
    }
    fn done(&mut self, o: Outcome) {
        self.busy -= 1;
        self.named();
        self.forget_cut();
        if self.busy == 0 {
            self.cmds.push(Cmd::LetGo);
        }
        if self.closing && self.busy == 0 {
            self.cmds.push(Cmd::Quit);
            return;
        }
        // The old name would leave an open note without its file. In the folder it can still be taken back.
        let undoable = o.undo.is_some() && self.st.page().is_none();
        if let Some(u) = o.undo {
            const MOST: usize = 50;
            if self.undo.len() == MOST {
                self.undo.remove(0);
            }
            self.undo.push(Step::Files(u));
        }
        if self.st.shelf.clone().follow(&o.moves) {
            self.change_shelf(|s, _| _ = s.follow(&o.moves));
        }
        if !o.text.is_empty() {
            self.say(o.text, undoable);
        }
        let here = self.st.tab().place.folder().zip(o.dir.as_ref()).is_some_and(|(a, b)| ops::same(a, b));
        let t = self.tab_mut();
        if here && !o.made.is_empty() {
            t.sel.clear();
            if o.name_it {
                t.query.clear();
                self.dirty.insert(Isle::Search);
                self.name_new = o.made.first().cloned();
            }
            self.tab_mut().wanted = o.made.into_iter().collect();
            self.show = true;
        }
        self.load();
        if !self.st.tab().query.is_empty() {
            self.hunt_soon();
        }
        disk::look_up_drives(&self.link);
    }
    /// The window is to go. Work that is under way is finished first.
    pub fn close(&mut self) -> bool {
        self.save_all();
        self.closing = self.busy > 0;
        !self.closing
    }
    /// Files were put in the clipboard, by us.
    pub fn clipped(&mut self, files: Vec<String>, cut: bool) {
        self.st.cut = if cut { files.into_iter().map(PathBuf::from).collect() } else { HashSet::new() };
        self.cut = clipboard::sequence();
        self.redo = true;
    }
    fn start_name(&mut self, p: PathBuf) {
        self.stop_typing();
        let Some(e) = self.st.tab().all.iter().find(|e| e.path == p) else { return };
        let mut t = TextBox::new(&e.name);
        // What kind of file it is usually stays.
        let stem = if e.dir { None } else { e.name.rfind('.').filter(|i| *i > 0) };
        t.place(0, false);
        t.place(stem.map_or(t.len(), |i| e.name[..i].chars().count()), true);
        if let Some(i) = (0..self.st.tab().shown.len()).find(|&i| self.st.tab().item(i).is_some_and(|e| e.path == p)) {
            self.reveal(i, None);
        }
        self.naming = Some(p);
        self.st.edit = Some((Field::Name, t));
        self.lay_name();
        self.dirty.insert(Isle::Name);
    }

    // ---- typing ----

    fn start_typing(&mut self, f: Field) {
        if f == Field::Address && self.st.edit.as_ref().is_some_and(|e| e.0 == f) {
            return;
        }
        self.stop_typing();
        let mut t = TextBox::new(&match f {
            Field::Address => self.st.tab().place.text(),
            Field::Search => self.st.tab().query.clone(),
            Field::Name | Field::Jump => return,
        });
        t.select_all();
        self.st.edit = Some((f, t));
        self.place_caret();
        self.dirty.insert(isle_of(f));
    }
    fn stop_typing(&mut self) {
        if let Some((f, _)) = self.st.edit.take() {
            let _ = self.caret.visual.SetIsVisible(false);
            self.place_caret();
            self.dirty.insert(isle_of(f));
            self.shut_jump();
            if self.naming.take().is_some() | self.naming_space.take().is_some() {
                self.lay_name();
            }
        }
    }
    /// Something else is clicked. A new name counts then; other text does not.
    fn leave_typing(&mut self) {
        if self.is_naming() {
            self.commit();
        } else {
            self.stop_typing();
        }
    }
    fn edit(&mut self, change: impl FnOnce(&mut TextBox)) {
        let Some((f, t)) = &mut self.st.edit else { return };
        change(t);
        let (f, text) = (*f, t.text.clone());
        self.dirty.insert(isle_of(f));
        if f == Field::Search && self.st.page().is_some() {
            return;
        }
        if f == Field::Search && self.st.tab().query != text {
            self.tab_mut().query = text.clone();
            self.arrange();
            self.scroll_to(0.0, None);
            self.hunt_soon();
        }
        if f == Field::Jump && self.st.jump.as_ref().is_some_and(|j| j.query != text) {
            if let Some(j) = &mut self.st.jump {
                j.query = text;
            }
            self.seek(true);
        }
        if f == Field::Name {
            self.lay_name();
        }
    }
    fn caret_to(&mut self, f: Field, x: f32, select: bool) {
        let left = self.panel(isle_of(f)).at.x + self.text_x;
        let sh = self.gfx.shared.clone();
        self.edit(|t| {
            let at = sh.char_at(&t.text, 14.0, 400, x - left, false);
            t.place(at, select);
        });
    }
    fn commit(&mut self) {
        let Some((f, t)) = self.st.edit.clone() else { return };
        if f == Field::Search && self.st.page().is_some() {
            // Enter again goes on to the next one.
            let mut found = false;
            self.write(|p| found = p.note.find(&t.text));
            if !found && !t.text.is_empty() {
                self.say(format!("\"{}\" is not in this note", t.text), false);
            }
            return;
        }
        let (naming, space) = (self.naming.clone(), self.naming_space.clone());
        self.stop_typing();
        if let Some(old) = space {
            return self.name_space(&old, t.text.trim());
        }
        if let Some(path) = naming {
            // Windows drops these at the end of a name anyway.
            let mut name = t.text.trim().trim_end_matches(['.', ' ']).to_string();
            if self.st.page().is_some() && !name.is_empty() {
                name += &path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                self.save_all();
                self.moving = Some((path.clone(), path.with_file_name(&name)));
            }
            if !name.is_empty() && path.file_name().is_none_or(|old| old.to_string_lossy() != name) {
                self.start(Job::Rename { path, name });
            } else {
                self.moving = None;
            }
            return;
        }
        if f == Field::Search {
            if self.st.tab().focus.is_none() && !self.st.tab().shown.is_empty() {
                self.tab_mut().click(0, Mods::default());
                self.chosen();
            }
            return;
        }
        let place = opened(whole(Place::parse(&expand(&t.text))));
        match place.folder() {
            // A share may take long to answer; its listing says if it is not there.
            Some(p) if !p.starts_with(r"\\") && p.is_file() => {
                self.cmds.push(Cmd::Open(p.to_string_lossy().into_owned()));
            }
            _ => self.go(place),
        }
    }

    /// Returns whether the key was for us.
    pub fn key(&mut self, k: VIRTUAL_KEY, m: Mods) -> bool {
        self.hide_tip();
        if self.menu.is_some() && self.key_menu(k) {
            return true;
        }
        let letter = |c: char| k.0 == c as u16;
        // What works everywhere.
        match k {
            VK_F5 => return self.did(Act::Refresh),
            VK_OEM_COMMA if m.ctrl && !m.alt => return self.did(Act::Settings),
            VK_F4 if !m.alt => return self.did(Act::Edit(Field::Address)),
            VK_F3 => return self.did(Act::Edit(Field::Search)),
            VK_LEFT if m.alt => return self.did(Act::Back),
            VK_RIGHT if m.alt => return self.did(Act::Forward),
            VK_UP if m.alt => return self.did(Act::Up),
            VK_RETURN if m.alt => return self.did(Act::Properties),
            VK_TAB if m.ctrl => {
                let n = self.st.tabs.len();
                return self.did(Act::Tab((self.st.now + if m.shift { n - 1 } else { 1 }) % n));
            }
            VK_APPS => return self.menu_by_key(),
            VK_F10 if m.shift => return self.menu_by_key(),
            _ if m.alt && !m.ctrl && letter('P') => return self.did(Act::Details),
            _ if m.alt && !m.ctrl => return letter('D') && self.did(Act::Edit(Field::Address)),
            _ if m.ctrl && !m.alt => {
                let act = match k.0 as u8 as char {
                    'T' if m.shift => Some(Act::Reopen),
                    'T' => Some(Act::NewTab),
                    'B' if !self.st.paper().is_some_and(|p| !p.read) => Some(Act::Side),
                    'W' => Some(Act::CloseTab(self.st.now)),
                    'L' => Some(Act::Edit(Field::Address)),
                    'P' => Some(Act::Jump),
                    'H' => Some(Act::Hidden),
                    'N' if !m.shift => Some(Act::NewNote),
                    'E' if self.st.beside.is_some() || self.st.page().is_none() && self.st.peek.as_ref().is_some_and(|k| is_note(&k.path)) => Some(Act::Beside),
                    'E' if self.st.page().is_some() => Some(Act::Read(self.st.writing())),
                    'F' | 'E' => Some(Act::Edit(Field::Search)),
                    'R' => Some(Act::Refresh),
                    '2' if m.shift => Some(Act::Grid(true)),
                    '6' if m.shift => Some(Act::Grid(false)),
                    _ => None,
                };
                if let Some(a) = act {
                    return self.did(a);
                }
            }
            _ => {}
        }
        if self.st.edit.is_some() {
            return self.key_in_text(k, m);
        }
        if self.st.paper().is_some() {
            return self.key_page(k, m);
        }
        let n = self.st.tab().shown.len() as isize;
        let v = self.view();
        let grid = self.st.grid(v.w);
        let cols = grid.cols as isize;
        let page = ((v.h / grid.cell.1) as isize - 1).max(1) * cols;
        let by = match k {
            VK_LEFT if self.st.kept.grid => -1,
            VK_RIGHT if self.st.kept.grid => 1,
            VK_UP => -cols,
            VK_DOWN => cols,
            VK_PRIOR => -page,
            VK_NEXT => page,
            VK_HOME => -n,
            VK_END => n,
            VK_RETURN => return self.did(if m.ctrl { Act::OpenInTab } else { Act::Open }),
            VK_BACK => return self.did(Act::Back),
            VK_ESCAPE => {
                let query = !self.st.tab().query.is_empty();
                return self.did(if query { Act::ClearSearch } else { Act::Deselect });
            }
            VK_SPACE if m.ctrl => {
                if let Some(f) = self.st.tab().focus {
                    self.tab_mut().click(f, Mods { ctrl: true, ..m });
                    self.chosen();
                }
                return true;
            }
            _ if m.ctrl && m.shift && letter('A') => {
                let t = self.tab_mut();
                t.sel = (0..n as usize).filter(|i| !t.sel.contains(i)).collect();
                self.chosen();
                return true;
            }
            _ if m.ctrl && letter('A') => {
                self.tab_mut().sel = (0..n as usize).collect();
                self.chosen();
                return true;
            }
            VK_F2 => {
                let space = self.st.tab().place.space().filter(|_| self.st.tab().sel.is_empty()).map(String::from);
                return self.did(space.map_or(Act::Rename, Act::NameSpace));
            }
            // For good is not offered, so this does nothing instead of something else.
            VK_DELETE if m.shift => return true,
            // Out of a workspace, not off the disk.
            VK_DELETE if self.st.tab().place.space().is_some() => return self.did(Act::TakeOut),
            VK_DELETE => return self.did(Act::Delete),
            _ if m.ctrl && letter('X') => return self.did(Act::Cut),
            _ if m.ctrl && letter('V') => return self.did(Act::Paste),
            _ if m.ctrl && letter('Z') => return self.did(Act::Undo),
            _ if m.ctrl && m.shift && letter('N') => return self.did(Act::NewFolder),
            _ if m.ctrl && letter('C') => return self.did(if m.shift { Act::CopyPath } else { Act::Copy }),
            _ => return false,
        };
        self.tab_mut().step(by, m);
        self.chosen();
        if let Some(f) = self.st.tab().focus {
            let on = quick(self.st.motion.follow());
            self.reveal(f, on);
        }
        true
    }
    fn did(&mut self, a: Act) -> bool {
        self.act(a);
        true
    }
    fn key_in_text(&mut self, k: VIRTUAL_KEY, m: Mods) -> bool {
        let by = |a, b| if m.ctrl { b } else { a };
        let step = match k {
            VK_LEFT => Some(by(Move::Left, Move::WordLeft)),
            VK_RIGHT => Some(by(Move::Right, Move::WordRight)),
            VK_HOME => Some(Move::Start),
            VK_END => Some(Move::End),
            _ => None,
        };
        if let Some(s) = step {
            self.edit(|t| t.go(s, m.shift));
            return true;
        }
        match k {
            VK_BACK => self.edit(|t| t.delete(by(Move::Left, Move::WordLeft))),
            VK_DELETE => self.edit(|t| t.delete(by(Move::Right, Move::WordRight))),
            VK_UP | VK_DOWN if self.st.jump.is_some() => self.step_jump(if k == VK_DOWN { 1 } else { -1 }),
            VK_RETURN if self.st.jump.is_some() => {
                let at = self.st.jump.as_ref().map_or(0, |j| j.at);
                self.jump_to(at, m.ctrl);
            }
            VK_RETURN => self.commit(),
            VK_ESCAPE => {
                if matches!(self.st.edit, Some((Field::Search, _))) {
                    self.act(Act::ClearSearch);
                } else {
                    self.stop_typing();
                }
            }
            // From the filter straight into what it found.
            VK_DOWN if matches!(self.st.edit, Some((Field::Search, _))) => {
                self.commit();
            }
            _ if m.ctrl && !m.alt => match k.0 as u8 as char {
                'A' => self.edit(|t| t.select_all()),
                'V' => {
                    if let Some(s) = clipboard::read_text(0) {
                        self.put(&s);
                    }
                }
                c @ ('C' | 'X') => {
                    let s = self.st.edit.as_ref().map(|e| e.1.selected()).unwrap_or_default();
                    if !s.is_empty() {
                        self.cmds.push(Cmd::Clip(Clip::Text(s)));
                        if c == 'X' {
                            self.edit(|t| t.insert(""));
                        }
                    }
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }
    fn put(&mut self, s: &str) {
        let s = if self.is_naming() { ops::clean_name(s) } else { s.to_string() };
        if !s.is_empty() {
            self.edit(|t| t.insert(&s));
        }
    }
    pub fn char(&mut self, u: u16) {
        if (0xD800..0xDC00).contains(&u) {
            self.high = u;
            return;
        }
        let pair = [std::mem::take(&mut self.high), u];
        let part = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
        let Some(Ok(c)) = char::decode_utf16(part.iter().copied()).next() else { return };
        if c.is_control() {
            return;
        }
        if self.st.edit.is_some() {
            return self.put(c.encode_utf8(&mut [0; 4]));
        }
        if let Some(p) = self.st.paper() {
            if !p.read {
                self.write(|p| p.note.insert(c.encode_utf8(&mut [0; 4])));
            }
            return;
        }
        // Letters typed one after the other are the start of a name.
        let (text, at) = &mut self.typed;
        if at.elapsed() > Duration::from_millis(900) {
            text.clear();
        }
        text.push(c);
        *at = Instant::now();
        let text = text.clone();
        if self.tab_mut().typed(&text) {
            self.chosen();
            if let Some(f) = self.st.tab().focus {
                let on = quick(self.st.motion.follow());
                self.reveal(f, on);
            }
        }
    }
    pub fn activated(&mut self, on: bool) {
        if !on {
            self.close_menu();
            self.save_all();
        } else {
            self.forget_cut();
            // Another window may have changed them.
            let shelf = store::load(&shelf_file());
            if shelf != self.st.shelf {
                self.st.shelf = shelf;
                self.shelf_changed();
            }
        }
        if self.st.edit.is_some() {
            let _ = self.caret.visual.SetIsVisible(on);
        }
        self.active = on;
        self.place_caret();
    }
}

/// Notes.
impl App {
    fn open_note(&mut self, p: PathBuf, ticket: u64) {
        self.watch = p.parent().and_then(|d| Watch::new(&self.link, ticket, d));
        let known = self.st.pages.contains_key(&p);
        let problem = self.take_in(&p).err();
        let t = self.tab_mut();
        t.loading = false;
        if !known {
            t.error = problem;
        } else if let Some(e) = problem {
            self.say(e, false);
        }
        self.relay = true;
        self.dirty.extend([Isle::Files, Isle::Details]);
        let root = vault::root(&p);
        if !known || self.st.vault.root != root {
            disk::vault(&self.link, root);
        }
    }
    /// Read a note, or read it again if another program has written to it.
    fn take_in(&mut self, p: &std::path::Path) -> std::result::Result<(), String> {
        let Some(page) = self.st.pages.get_mut(p) else {
            self.st.pages.insert(p.into(), Page::new(Note::read(p)?));
            return Ok(());
        };
        let now = stamp(p);
        if !page.note.changed() && now.is_some() && now != page.note.stamp {
            let done = page.note.renew(p);
            page.words = page.note.words();
            return done;
        }
        Ok(())
    }
    fn lay_page(&mut self) {
        let w = self.view().w;
        let sh = self.gfx.shared.clone();
        let Some(path) = self.st.tab().place.note().map(PathBuf::from) else { return };
        if let Some(p) = self.st.pages.get_mut(&path) {
            p.narrow(false);
            p.lay(&sh, w, &path);
        }
        self.place_caret();
    }
    fn place_caret(&mut self) {
        let on = self.active && self.st.edit.is_none();
        let (c, other, down) = if self.st.beside.is_some() { (&self.side_caret, &self.files.caret, PEEK) } else { (&self.files.caret, &self.side_caret, 0.0) };
        let _ = other.visual.SetIsVisible(false);
        if let Some(p) = self.st.paper().filter(|p| !p.read && on) {
            let (x, y, h) = p.spot(p.note.caret);
            let r = rect(p.x + x - 0.75, down + y + h * 0.12, 1.6, h * 0.76).scale(self.k);
            let _ = self.gfx.compositor.CreateColorBrushWithColor(smooth_compose::glass::ui_color(self.st.pal.accent)).and_then(|b| c.visual.SetBrush(&b));
            let _ = c.place(r);
            let _ = c.visual.SetIsVisible(true);
        } else {
            let _ = c.visual.SetIsVisible(false);
        }
    }
    /// Change something about the note in front, and show it.
    fn write(&mut self, change: impl FnOnce(&mut Page)) {
        const REST: Duration = Duration::from_millis(900);
        let Some(path) = self.st.in_hand().map(PathBuf::from) else { return };
        let Some(p) = self.st.pages.get_mut(&path) else { return };
        let (rev, high, was) = (p.note.rev, p.high, p.note.changed());
        change(p);
        let wrote = p.note.rev != rev;
        let words = p.words;
        if wrote {
            p.free();
            p.words = p.note.words();
        }
        let (grown, count) = (p.high, p.words != words);
        if self.st.beside.is_some() {
            if wrote {
                self.save = Some(Instant::now() + REST);
                self.after(REST.as_millis() as u32 + 10);
            }
            self.dirty.insert(Isle::Details);
            self.lay_beside();
            if self.too_long() {
                return self.beside_to_tab();
            }
            self.place_caret();
            return self.see_beside();
        }
        self.lay_page();
        let new = self.st.page().map_or(grown, |p| p.high);
        self.redo = true;
        if wrote {
            self.save = Some(Instant::now() + REST);
            self.after(REST.as_millis() as u32 + 10);
            self.dirty.insert(Isle::Details);
            if !was {
                self.dirty.insert(Isle::Files);
            }
        }
        if count {
            self.lay_pill(false);
            self.dirty.insert(Isle::Pill);
        }
        if new != high {
            self.scroll_to(self.files.scroll.target(), None);
        }
        self.see_caret();
    }
    fn see_caret(&mut self) {
        if self.st.beside.is_some() {
            return self.see_beside();
        }
        let Some(p) = self.st.page().filter(|p| !p.read) else { return };
        let (_, y, h) = p.spot(p.note.caret);
        let (at, v) = (self.files.scroll.target(), self.view());
        let tail = TAIL.min(v.h * 0.3);
        let to = if y < at + 10.0 {
            y - 10.0
        } else if y + h > at + v.h - tail {
            y + h - v.h + tail
        } else {
            return;
        };
        self.scroll_to(to, quick(self.st.motion.follow()));
    }
    fn save_all(&mut self) {
        self.save = None;
        let mut say = None;
        let moving = self.moving.as_ref().map(|m| m.0.clone());
        for (path, p) in self.st.pages.iter_mut().filter(|p| p.1.note.changed() && moving.as_ref() != Some(p.0)) {
            match p.note.save(path) {
                Ok(other) => {
                    p.stuck = false;
                    let leaf = vault::leaf(path.clone(), &p.note.text());
                    if let Some(l) = self.st.vault.notes.iter_mut().find(|l| l.path == *path) {
                        *l = leaf;
                    }
                    if let Some(o) = other {
                        // From now on this is about what they wrote.
                        let _ = p.note.renew(path);
                        p.words = p.note.words();
                        self.relay = true;
                        say = Some(format!("Another program changed this note. Yours is in \"{}\"", o.file_name().unwrap_or_default().to_string_lossy()));
                    }
                }
                Err(e) => {
                    if !std::mem::replace(&mut p.stuck, true) {
                        say = Some(format!("Not saved. {e}"));
                    }
                }
            }
            self.dirty.extend([Isle::Files, Isle::Details]);
        }
        if let Some(s) = say {
            self.say(s, false);
        }
    }
    /// Whether the window has to stay, because something could not be saved. Asked twice, it goes.
    pub fn unsaved(&mut self) -> bool {
        self.moving = None;
        self.save_all();
        let stuck = self.st.pages.values().any(|p| p.note.changed());
        if stuck && !std::mem::replace(&mut self.warned, true) {
            self.say("A note could not be saved. Close again to leave it".into(), false);
            return true;
        }
        false
    }
    /// A note got its new name, or did not.
    fn named(&mut self) {
        let Some((old, new)) = self.moving.take() else { return };
        if old.exists() || !new.exists() {
            return;
        }
        if let Some(p) = self.st.pages.remove(&old) {
            self.st.pages.insert(new.clone(), p);
        }
        for t in &mut self.st.tabs {
            for p in std::iter::once(&mut t.place).chain(&mut t.back).chain(&mut t.forward) {
                if p.note() == Some(&old) {
                    *p = Place::Note(new.clone());
                }
            }
        }
        disk::vault(&self.link, vault::root(&new));
        self.dirty.extend([Isle::Tabs, Isle::Address, Isle::Search]);
    }
    fn new_note(&mut self) {
        let place = self.st.tab().place.clone();
        let Some(dir) = place.folder().or(place.note().and_then(|p| p.parent())) else {
            return self.say("Open a folder first, then make a note in it".into(), false);
        };
        let name = |n: usize| if n == 1 { "Untitled.md".to_string() } else { format!("Untitled {n}.md") };
        for p in (1..1000).map(|n| dir.join(name(n))) {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(_) => {
                    self.go(Place::Note(p.clone()));
                    return self.name_note(p);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return self.say(format!("No note was made. {e}"), false),
            }
        }
    }
    fn name_note(&mut self, p: PathBuf) {
        self.stop_typing();
        let mut t = TextBox::new(&vault::name(&p));
        t.select_all();
        self.naming = Some(p);
        self.st.edit = Some((Field::Name, t));
        self.relay = true;
        self.dirty.insert(Isle::Name);
        self.place_caret();
    }
    fn on_page(&self, x: f32, y: f32) -> Option<On> {
        let p = self.st.page()?;
        let (fx, fy) = self.in_files(x, y);
        Some(p.on(fx - p.x, fy))
    }
    fn press_page(&mut self, x: f32, y: f32, m: Mods, twice: bool) {
        if let Some(on) = self.on_page(x, y) {
            self.press_paper(on, m, twice);
        }
    }
    fn press_paper(&mut self, on: On, m: Mods, twice: bool) {
        let (read, line) = self.st.paper().map_or((true, 0), |p| (p.read, p.note.caret.line));
        match on {
            On::Task(i) => self.write(|p| p.note.tick(i)),
            // In the line being written, a click is about the letters.
            On::Link(to, at) if read || at.line != line || m.ctrl => {
                if let Some(here) = self.st.in_hand().map(PathBuf::from) {
                    self.follow(to, here, m.ctrl);
                }
            }
            On::Text(p) | On::Link(_, p) => {
                self.write(|page| {
                    page.free();
                    if twice {
                        let word = page.note.word(p);
                        page.note.place(word.0, false);
                        page.note.place(word.1, true);
                    } else {
                        page.note.place(p, m.shift);
                    }
                });
                if !twice {
                    self.down = Some(Down::Page);
                }
            }
        }
    }
    fn follow(&mut self, to: To, here: PathBuf, tab: bool) {
        if self.st.vault.root != vault::root(&here) {
            return self.say("Still looking at the notes around this one".into(), false);
        }
        let dir = here.parent().unwrap_or(&here).to_path_buf();
        let path = match to {
            // Only what a browser opens; other addresses may start programs.
            To::Web(w) if w.starts_with("https://") || w.starts_with("http://") || w.starts_with("mailto:") => return self.cmds.push(Cmd::Open(w)),
            To::Web(w) if w.contains("://") => return self.say("This kind of link is not opened from a note".into(), false),
            To::Web(w) => {
                let p = dir.join(w.split('#').next().unwrap_or_default().replace("%20", " ").replace('/', "\\"));
                let p = std::path::absolute(&p).unwrap_or(p);
                if p.is_dir() {
                    return self.go(Place::Folder(p));
                }
                if !p.is_file() {
                    return self.say("The file of this link is not there".into(), false);
                }
                if !is_note(&p) {
                    // Shown, not started: a note may come from anybody.
                    let folder = p.parent().map(|d| Place::Folder(d.into())).unwrap_or(Place::Home);
                    self.go(folder);
                    self.tab_mut().wanted.insert(p);
                    self.show = true;
                    return;
                }
                p
            }
            // To a heading of the same note.
            To::Note(n) if n.is_empty() => return,
            To::Note(n) => match self.st.vault.find(&n, &here) {
                Some(p) => p,
                None => {
                    let name = ops::clean_name(n.rsplit(['/', '\\']).next().unwrap_or(&n));
                    let p = dir.join(format!("{}.md", name.trim().trim_end_matches(".md")));
                    if name.trim().is_empty() {
                        return;
                    }
                    match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
                        Ok(_) => self.say(format!("Made the note \"{}\"", vault::name(&p)), false),
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(e) => return self.say(format!("No note was made. {e}"), false),
                    }
                    p
                }
            },
        };
        if tab {
            self.open_tab(Place::Note(path), true);
        } else {
            self.go(Place::Note(path));
        }
    }
    fn page_menu(&mut self, x: f32, y: f32) {
        let Some(p) = self.st.paper() else { return };
        let some = p.note.caret != p.note.anchor;
        let mut v = vec![];
        if some {
            if !p.read {
                v.push(item(g::CUT, "Cut", "Ctrl X", Act::Cut));
            }
            v.push(item(g::COPY, "Copy", "Ctrl C", Act::Copy));
        }
        if !p.read {
            v.push(item(g::PASTE, "Paste", "Ctrl V", Act::Paste));
        }
        v.push(item(' ', "Select all", "Ctrl A", Act::SelectAll));
        v.push(line());
        if !p.read {
            v.extend([item(g::LINK, "Link to a note", "Ctrl K", Act::NoteLink), item(g::TASK, "Task", "Ctrl Enter", Act::Task), line()]);
        }
        if self.st.beside.is_some() {
            v.extend([item(g::OPEN, "Open it with more room", "", Act::Open), item(g::CHECK, "Done", "Esc", Act::Beside)]);
            return self.open_menu(v, x, y);
        }
        v.extend([
            item(g::SPACE, "Add to a workspace", "", Act::SpaceMenu),
            item(g::RENAME, "Rename", "F2", Act::Rename),
            item(g::OPEN, "Open with another program", "", Act::Open),
            item(g::LINK, "Copy as path", "Ctrl Shift C", Act::CopyPath),
            item(g::REVEAL, "Show in Windows Explorer", "", Act::Reveal),
            item(g::INFO, "Properties", "Alt Enter", Act::Properties),
        ]);
        self.open_menu(v, x, y);
    }
    /// What an action means for a note. Returns whether it means anything.
    fn act_page(&mut self, a: &Act) -> bool {
        let Some(path) = self.st.in_hand().map(PathBuf::from) else { return false };
        let writing = self.st.paper().is_some_and(|p| !p.read);
        let text = |a: &App| a.st.paper().map(|p| p.note.selected()).unwrap_or_default();
        match a {
            Act::Read(on) => {
                if let Some(p) = self.st.pages.get_mut(&path) {
                    p.read = *on;
                }
                self.relay = true;
                self.dirty.extend([Isle::Files, Isle::Pill]);
            }
            Act::Around(s) if writing => self.write(|p| p.note.around(s)),
            Act::NoteLink if writing => self.write(|p| p.note.link()),
            Act::Task if writing => self.write(|p| p.note.task()),
            Act::SelectAll => self.write(|p| {
                p.note.place(Pos::default(), false);
                p.note.place(p.note.last(), true);
            }),
            Act::Line(i) => {
                let y = self.st.page().and_then(|p| Some(p.blocks.get(*i)?.y)).unwrap_or(0.0);
                self.scroll_to(y - 8.0, self.st.motion.panel());
            }
            Act::Copy | Act::Cut => {
                let s = text(self);
                if !s.is_empty() {
                    self.cmds.push(Cmd::Clip(Clip::Text(s.replace('\n', "\r\n"))));
                    if *a == Act::Cut && writing {
                        self.write(|p| _ = p.note.delete());
                    }
                }
            }
            Act::Paste => {
                if let Some(s) = clipboard::read_text(0).filter(|_| writing) {
                    self.write(|p| {
                        p.note.pause();
                        p.note.insert(&s);
                        p.note.pause();
                    });
                }
            }
            Act::Undo if self.st.note.as_ref().is_none_or(|n| !n.1) => {
                if writing {
                    self.write(|p| _ = p.note.undo());
                }
            }
            Act::Rename => self.name_note(path),
            Act::Open => {
                self.save_all();
                self.cmds.push(Cmd::Open(path.to_string_lossy().into_owned()));
            }
            Act::CopyPath => self.cmds.push(Cmd::Clip(Clip::Text(format!("\"{}\"", path.display())))),
            Act::Reveal => self.cmds.push(Cmd::Reveal(path.to_string_lossy().into_owned())),
            Act::Properties => self.cmds.push(Cmd::Properties(path.to_string_lossy().into_owned())),
            Act::Around(_) | Act::NoteLink | Act::Task | Act::Delete | Act::NewFolder | Act::Deselect | Act::OpenInTab => {}
            _ => return false,
        }
        true
    }
    fn key_page(&mut self, k: VIRTUAL_KEY, m: Mods) -> bool {
        let writing = self.st.paper().is_some_and(|p| !p.read);
        let view = if self.st.beside.is_some() { self.panel(Isle::Details).at } else { self.view() };
        let letter = |c: char| m.ctrl && !m.alt && k.0 == c as u16;
        if !writing {
            let by = match k {
                VK_UP => -60.0,
                VK_DOWN => 60.0,
                VK_PRIOR => -view.h * 0.9,
                VK_NEXT | VK_SPACE => view.h * 0.9,
                VK_HOME => -1e7,
                VK_END => 1e7,
                VK_BACK => return self.did(Act::Back),
                VK_F2 => return self.did(Act::Rename),
                _ if letter('C') => return self.did(if m.shift { Act::CopyPath } else { Act::Copy }),
                _ if letter('A') => return self.did(Act::SelectAll),
                _ => return false,
            };
            self.scroll_to(self.files.scroll.target() + by, quick(self.st.motion.follow()));
            return true;
        }
        let (ctrl, shift) = (m.ctrl, m.shift);
        match k {
            VK_LEFT | VK_RIGHT => self.write(|p| {
                p.free();
                let (a, b) = p.note.selection();
                let left = k == VK_LEFT;
                // The arrows leave a selection at its end.
                let to = if a != b && !shift && !ctrl {
                    if left {
                        a
                    } else {
                        b
                    }
                } else if left {
                    p.note.left(p.note.caret, ctrl)
                } else {
                    p.note.right(p.note.caret, ctrl)
                };
                p.note.place(to, shift);
            }),
            VK_UP if !ctrl => self.write(|p| p.up_down(-1.0, shift)),
            VK_DOWN if !ctrl => self.write(|p| p.up_down(1.0, shift)),
            VK_PRIOR => self.write(|p| p.up_down(-view.h * 0.8, shift)),
            VK_NEXT => self.write(|p| p.up_down(view.h * 0.8, shift)),
            VK_HOME if ctrl => self.write(|p| p.note.place(Pos::default(), shift)),
            VK_END if ctrl => self.write(|p| p.note.place(p.note.last(), shift)),
            VK_HOME | VK_END => self.write(|p| p.edge(k == VK_END, shift)),
            VK_RETURN if ctrl => return self.did(Act::Task),
            VK_RETURN => self.write(|p| if shift { p.note.insert("\n") } else { p.note.enter() }),
            VK_BACK => self.write(|p| p.note.backspace(ctrl)),
            VK_DELETE => self.write(|p| p.note.delete_right(ctrl)),
            VK_TAB => self.write(|p| p.note.indent(shift)),
            VK_F2 => return self.did(Act::Rename),
            VK_ESCAPE if self.st.beside.is_some() && self.st.paper().is_some_and(|p| p.note.caret == p.note.anchor) => self.leave_beside(),
            VK_ESCAPE => self.write(|p| p.note.place(p.note.caret, false)),
            _ if letter('A') => return self.did(Act::SelectAll),
            _ if letter('B') => return self.did(Act::Around("**")),
            _ if letter('I') => return self.did(Act::Around("*")),
            _ if letter('K') => return self.did(Act::NoteLink),
            _ if letter('C') => return self.did(if shift { Act::CopyPath } else { Act::Copy }),
            _ if letter('X') => return self.did(Act::Cut),
            _ if letter('V') => return self.did(Act::Paste),
            _ if letter('Y') || letter('Z') && shift => self.write(|p| _ = p.note.redo()),
            _ if letter('Z') => self.write(|p| _ = p.note.undo()),
            _ if letter('S') => self.save_all(),
            _ => return false,
        }
        true
    }
}

fn isle_of(f: Field) -> Isle {
    match f {
        Field::Address => Isle::Address,
        Field::Search => Isle::Search,
        Field::Name => Isle::Name,
        Field::Jump => Isle::Jump,
    }
}
/// Glass over other glass.
fn floats(i: Isle) -> bool {
    matches!(i, Isle::Pill | Isle::Note | Isle::Name | Isle::Jump | Isle::Tip)
}
/// The bar that says how far one has scrolled, in the coordinates of the view.
fn bar_rect(w: f32, h: f32, limit: f32, at: f32) -> Rect {
    let room = h - 12.0;
    let long = (room * h / (h + limit)).clamp(28.0, room.max(28.0));
    rect(w - 9.0, 2.0 + (room - long) * at / limit.max(1.0), 4.0, long)
}

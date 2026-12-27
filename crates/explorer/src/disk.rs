//! Reading folders, pictures and drives, on threads of their own. Nothing here changes a file.
use crate::model::{Entry, Place};
use crate::shelf::Item;
use smooth_platform::image::Pixels;
use smooth_platform::util::{hwnd, id, text, thread, to_local};
use smooth_platform::{apps, stats, wallpaper};
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WAKE: u32 = WM_APP + 1;

/// A picture: of what, and how many pixels.
pub type Key = (String, u32);

pub enum Msg {
    Listed(u64, std::result::Result<Vec<Entry>, String>),
    /// What a search has found so far, and whether that is all.
    Found(u64, Vec<Entry>, bool),
    /// Files to choose from.
    Pool(u64, Vec<Entry>),
    Picture(Key, Option<Pixels>),
    Drives(Vec<Entry>),
    /// And what it was taken from.
    Accent(Option<smooth_core::color::Color>, String),
    Vault(crate::vault::Vault),
    /// The beginning of a file that is looked at from outside, and when that was written.
    Peek(PathBuf, i64, std::result::Result<crate::look::Seen, String>),
    /// Something that plays a file, or why there is none.
    Player(PathBuf, std::result::Result<windows::Media::Playback::MediaPlayer, String>),
    /// Something in the folder with this ticket is different now.
    Changed(u64),
    /// Files were changed, or not.
    Done(crate::ops::Outcome),
}

/// How threads talk to the window.
#[derive(Clone)]
pub struct Link {
    win: isize,
    box_: Arc<Mutex<Post>>,
}

#[derive(Default)]
struct Post {
    all: Vec<Msg>,
    /// The window was told, and has not looked yet.
    told: bool,
    /// When pictures were last brought.
    last: Option<Instant>,
}

impl Link {
    pub fn new(win: HWND) -> Link {
        Link { win: id(win), box_: Default::default() }
    }
    pub fn send(&self, m: Msg) {
        self.put(m, false)
    }
    /// `more` are on their way. Every picture has things painted again, so they come some at a time.
    fn put(&self, m: Msg, more: bool) {
        const APART: Duration = Duration::from_millis(40);
        let tell = {
            let mut b = self.box_.lock().unwrap();
            let wait = more && b.last.is_some_and(|t| t.elapsed() < APART);
            if !wait && matches!(m, Msg::Picture(..)) {
                b.last = Some(Instant::now());
            }
            b.all.push(m);
            !wait && !std::mem::replace(&mut b.told, true)
        };
        if tell {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.win)), WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    pub fn take(&self) -> Vec<Msg> {
        let mut b = self.box_.lock().unwrap();
        b.told = false;
        std::mem::take(&mut b.all)
    }
}

/// The user's own folders, wherever they have been moved to.
pub fn known() -> Vec<(&'static str, PathBuf)> {
    let ids =
        [("Desktop", FOLDERID_Desktop), ("Downloads", FOLDERID_Downloads), ("Documents", FOLDERID_Documents), ("Pictures", FOLDERID_Pictures), ("Music", FOLDERID_Music), ("Videos", FOLDERID_Videos)];
    ids.into_iter()
        .filter_map(|(name, f)| unsafe {
            let p = SHGetKnownFolderPath(&f, KF_FLAG_DEFAULT, None).ok()?;
            Some((name, PathBuf::from(smooth_platform::util::take(p))))
        })
        .collect()
}

/// What Windows calls files, by their ending.
pub type Kinds = HashMap<String, String>;
pub fn kinds() -> Kinds {
    HashMap::new()
}
fn kind_of(ext: &str, dir: bool, cache: &mut Kinds) -> String {
    if dir {
        return "File folder".into();
    }
    if let Some(k) = cache.get(ext) {
        return k.clone();
    }
    let mut i = SHFILEINFOW::default();
    let name = HSTRING::from(if ext.is_empty() { "file".to_string() } else { format!("a.{ext}") });
    // Only the name is looked at, never a file.
    unsafe { SHGetFileInfoW(&name, FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES) };
    let k = text(&i.szTypeName);
    cache.insert(ext.into(), k.clone());
    k
}

pub fn entry(name: String, path: PathBuf, m: &std::fs::Metadata, kinds: &mut HashMap<String, String>) -> Entry {
    const HIDDEN: u32 = 2;
    // A link to a folder is a folder.
    let dir = m.is_dir() || (m.file_type().is_symlink() && path.is_dir());
    let secs = (m.last_write_time() / 10_000_000) as i64 - 11_644_473_600;
    let mut e = Entry { name, path, dir, size: if dir { 0 } else { m.len() }, modified: if secs > 0 { to_local(secs) } else { 0 }, hidden: m.file_attributes() & HIDDEN != 0, ..Default::default() };
    e.kind = kind_of(&e.ext(), dir, kinds);
    e
}

fn folder(p: &Path) -> std::result::Result<Vec<Entry>, String> {
    let list = std::fs::read_dir(p).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "This folder is not there any more.".to_string(),
        std::io::ErrorKind::PermissionDenied => "Windows does not let you look into this folder.".to_string(),
        std::io::ErrorKind::NotADirectory => "This is not a folder.".to_string(),
        _ => e.to_string(),
    })?;
    let mut kinds = HashMap::new();
    Ok(list.flatten().filter_map(|f| Some(entry(f.file_name().to_string_lossy().into_owned(), f.path(), &f.metadata().ok()?, &mut kinds))).collect())
}

pub fn one(name: Option<&str>, p: PathBuf, kinds: &mut HashMap<String, String>) -> Option<Entry> {
    let m = std::fs::metadata(&p).ok()?;
    let name = name.map_or_else(|| crate::model::folder_name(&p), str::to_string);
    Some(Entry { hidden: false, ..entry(name, p, &m, kinds) })
}

fn home() -> Vec<Entry> {
    let mut kinds = HashMap::new();
    let mut v: Vec<Entry> = known().into_iter().filter_map(|(n, p)| one(Some(n), p, &mut kinds)).collect();
    v.extend(apps::recent(24).into_iter().filter_map(|(_, p)| one(None, p.into(), &mut kinds)));
    v
}

/// The newest pictures and films, a few folders deep.
fn gallery() -> Vec<Entry> {
    const MOST: usize = 600;
    let mut kinds = HashMap::new();
    let mut todo: Vec<(PathBuf, u32)> = known().into_iter().filter(|k| k.0 == "Pictures").map(|k| (k.1, 0)).collect();
    let (mut out, mut looked) = (vec![], 0);
    while let Some((dir, deep)) = todo.pop() {
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            looked += 1;
            let Ok(m) = f.metadata() else { continue };
            if m.is_dir() && deep < 5 && looked < 50_000 {
                todo.push((f.path(), deep + 1));
            } else if m.is_file() {
                let e = entry(f.file_name().to_string_lossy().into_owned(), f.path(), &m, &mut kinds);
                if e.pictured() && !e.hidden {
                    out.push(e);
                }
            }
        }
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.modified));
    out.truncate(MOST);
    out
}

pub fn drives() -> Vec<Entry> {
    stats::disks()
        .into_iter()
        .map(|d| Entry {
            name: format!("{} ({}:)", if d.label.is_empty() { "Local Disk" } else { &d.label }, d.letter),
            path: format!("{}:\\", d.letter).into(),
            dir: true,
            kind: "Drive".into(),
            space: Some((d.free, d.total)),
            ..Default::default()
        })
        .collect()
}

/// What a workspace points to. What is not there any more, or not now, is listed all the same.
fn gathered(items: &[Item]) -> Vec<Entry> {
    let mut kinds = HashMap::new();
    let gone = |i: &Item| Entry { name: crate::model::folder_name(&i.path), path: i.path.clone(), dir: i.dir, kind: "Not there".into(), gone: true, ..Default::default() };
    items.iter().map(|i| one(None, i.path.clone(), &mut kinds).unwrap_or_else(|| gone(i))).collect()
}

/// `items` are those of a workspace.
pub fn list(link: &Link, ticket: u64, place: Place, items: Vec<Item>) {
    let link = link.clone();
    thread("list", move || {
        link.send(Msg::Listed(
            ticket,
            match place {
                Place::Home => Ok(home()),
                Place::Gallery => Ok(gallery()),
                Place::Computer => Ok(drives()),
                Place::Folder(p) => folder(&p),
                Place::Space(_) => Ok(gathered(&items)),
                // It is read where it is shown.
                Place::Note(_) => Ok(vec![]),
            },
        ))
    });
}

/// Read the notes around one.
pub fn vault(link: &Link, root: PathBuf) {
    let link = link.clone();
    thread("vault", move || link.send(Msg::Vault(crate::vault::Vault::read(root))));
}

pub fn look_up_drives(link: &Link) {
    let link = link.clone();
    thread("drives", move || link.send(Msg::Drives(drives())));
}

/// The colour Smooth takes from the wallpaper.
pub fn accent(link: &Link, at: (i32, i32), was: String) {
    let link = link.clone();
    thread("accent", move || {
        let wall = wallpaper::current(at.0, at.1);
        // Reading a large picture takes longer than everything else at the start.
        let from = match &wall {
            wallpaper::Picture::File(f) => format!("{f}|{}", std::fs::metadata(f).map_or(0, |m| m.last_write_time())),
            wallpaper::Picture::Colour(r, g, b) => format!("{r} {g} {b}"),
        };
        if from != was {
            let small = wallpaper::pixels(&wall, 320, 180);
            link.send(Msg::Accent(smooth_core::color::accent(&small.rgba()), from));
        }
    });
}

/// Draws pictures of files. What was asked for last comes first, because that is what one looks at.
#[derive(Clone)]
pub struct Pictures(Arc<Queue>);
type Queue = (Mutex<Vec<(Key, PathBuf)>>, Condvar);

impl Pictures {
    pub fn new(link: &Link) -> Pictures {
        let p = Pictures(Default::default());
        for _ in 0..3 {
            let (p, link) = (p.clone(), link.clone());
            thread("pictures", move || loop {
                let (key, path) = {
                    let mut q = p.0 .0.lock().unwrap();
                    loop {
                        match q.pop() {
                            Some(x) => break x,
                            None => q = p.0 .1.wait(q).unwrap(),
                        }
                    }
                };
                // The shell fails now and then when it is asked for much at once.
                let draw = |n: u64| {
                    std::thread::sleep(Duration::from_millis(n * 150));
                    apps::preview(&path.to_string_lossy(), key.1 as i32)
                };
                let made = (0..3).find_map(draw);
                let more = !p.0 .0.lock().unwrap().is_empty();
                link.put(Msg::Picture(key, made), more);
            });
        }
        p
    }
    pub fn ask(&self, key: Key, path: PathBuf) {
        self.0 .0.lock().unwrap().push((key, path));
        self.0 .1.notify_one();
    }
    /// Nobody is looking at those any more. Returns them, so that they can be asked for again.
    pub fn forget(&self) -> Vec<Key> {
        self.0 .0.lock().unwrap().drain(..).map(|x| x.0).collect()
    }
}

/// Tells when something in a folder changes, until it is dropped.
pub struct Watch(HANDLE);

impl Watch {
    pub fn new(link: &Link, ticket: u64, dir: &Path) -> Option<Watch> {
        unsafe {
            let stop = CreateEventW(None, true, false, None).ok()?;
            let mut mine = HANDLE::default();
            let me = GetCurrentProcess();
            DuplicateHandle(me, stop, me, &mut mine, 0, false, DUPLICATE_SAME_ACCESS).ok()?;
            let (mine, dir, link) = (id(HWND(mine.0)), HSTRING::from(dir.as_os_str()), link.clone());
            thread("watch", move || {
                let stop = HANDLE(mine as _);
                let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
                if let Ok(c) = FindFirstChangeNotificationW(&dir, false, what) {
                    while WaitForMultipleObjects(&[stop, c], false, INFINITE).0 == WAIT_OBJECT_0.0 + 1 {
                        // Changes come in swarms.
                        if WaitForSingleObject(stop, 200) == WAIT_OBJECT_0 {
                            break;
                        }
                        link.send(Msg::Changed(ticket));
                        if FindNextChangeNotification(c).is_err() {
                            break;
                        }
                    }
                    let _ = FindCloseChangeNotification(c);
                }
                let _ = CloseHandle(stop);
            });
            Some(Watch(stop))
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_a_real_folder() {
        let dir = std::env::temp_dir().join(format!("smooth-explorer-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("żółw.txt"), b"12345").unwrap();
        let v = folder(&dir).unwrap();
        std::fs::remove_file(dir.join("żółw.txt")).unwrap();
        std::fs::remove_dir(dir.join("sub")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
        let f = v.iter().find(|e| e.name == "żółw.txt").unwrap();
        assert!(v.len() == 2 && f.size == 5 && !f.dir && f.modified > 0 && !f.kind.is_empty());
        assert!(v.iter().any(|e| e.dir && e.name == "sub"));
        assert!(folder(&dir).is_err());
    }
}

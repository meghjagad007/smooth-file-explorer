//! What changes files. Windows itself does the work, as it does for its own Explorer: it shows the progress, asks
//! about names that are taken and for administrator rights, and fills the Recycle Bin. What went where is noted down,
//! so that it can be taken back.
use crate::disk::{Link, Msg};
use crate::model::count;
use smooth_platform::clipboard;
use smooth_platform::util::{hwnd, take};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Copy {
        from: Vec<PathBuf>,
        to: PathBuf,
    },
    /// `clip` is the state of the clipboard these came from, which is empty afterwards.
    Move {
        from: Vec<PathBuf>,
        to: PathBuf,
        clip: u32,
    },
    Rename {
        path: PathBuf,
        name: String,
    },
    NewFolder {
        dir: PathBuf,
    },
    /// An empty text file.
    NewFile {
        dir: PathBuf,
    },
    Zip {
        paths: Vec<PathBuf>,
    },
    Unzip {
        path: PathBuf,
    },
    /// To the Recycle Bin.
    Delete {
        paths: Vec<PathBuf>,
    },
    Undo(Undo),
}

/// How to take something back. Nothing in here can lose a file.
#[derive(Clone, Debug, PartialEq)]
pub enum Undo {
    /// What was made goes to the Recycle Bin.
    Recycle(Vec<PathBuf>),
    /// Where things are, and where they were.
    Back(Vec<(PathBuf, PathBuf)>),
    /// Where things are in the Recycle Bin, and where they were.
    Restore(Vec<(PathBuf, PathBuf)>),
}

impl Undo {
    pub fn name(&self) -> &'static str {
        match self {
            Undo::Recycle(_) => "Undo new items",
            Undo::Back(_) => "Undo move or rename",
            Undo::Restore(_) => "Undo delete",
        }
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    /// Said to whoever asked for it. Empty if there is nothing to say.
    pub text: String,
    /// The folder where something came to be.
    pub dir: Option<PathBuf>,
    pub made: Vec<PathBuf>,
    pub undo: Option<Undo>,
    /// A new folder wants a name.
    pub name_it: bool,
    /// Where things were, and where they are now.
    pub moves: Vec<(PathBuf, PathBuf)>,
}

/// What Windows says it did with one thing.
struct Did {
    from: PathBuf,
    to: Option<PathBuf>,
    result: HRESULT,
}

type Log = Rc<RefCell<Vec<Did>>>;

fn path_of(i: Ref<IShellItem>) -> Option<PathBuf> {
    unsafe { Some(PathBuf::from(take(i.as_ref()?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?))) }
}

#[implement(IFileOperationProgressSink)]
struct Sink(Log);
impl Sink {
    fn note(&self, from: Ref<IShellItem>, to: Ref<IShellItem>, result: HRESULT) -> Result<()> {
        self.0.borrow_mut().push(Did { from: path_of(from).unwrap_or_default(), to: path_of(to), result });
        Ok(())
    }
}
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, i: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(i, new, r)
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(i, new, r)
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(i, new, r)
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, i: Ref<IShellItem>, r: HRESULT, bin: Ref<IShellItem>) -> Result<()> {
        self.note(i, bin, r)
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.0.borrow_mut().push(Did { from: PathBuf::new(), to: path_of(new), result: r });
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// `C:\\RUNNER~1` as it is really called. Windows tells of files by that name only.
pub fn long(p: &Path) -> PathBuf {
    if !p.to_string_lossy().contains('~') {
        return p.into();
    }
    let mut b = vec![0u16; 32768];
    let n = unsafe { windows::Win32::Storage::FileSystem::GetLongPathNameW(&HSTRING::from(p.as_os_str()), Some(&mut b)) } as usize;
    if n == 0 || n > b.len() {
        p.into()
    } else {
        String::from_utf16_lossy(&b[..n]).into()
    }
}
fn low(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}
pub fn same(a: &Path, b: &Path) -> bool {
    low(a) == low(b)
}
/// The names there are in some folders, as whole paths. What gets one of them took the place of something.
fn there<'a>(dirs: impl Iterator<Item = &'a Path>) -> HashSet<String> {
    let dirs: HashSet<&Path> = dirs.collect();
    dirs.into_iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|f| low(&f.path())).collect()
}
/// The shell knows only one kind of slash.
fn item(p: &Path) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(p.to_string_lossy().replace('/', "\\")), None) }
}

/// Who asks, and whether Windows may ask back.
#[derive(Clone, Copy)]
struct Desk {
    win: isize,
    quiet: bool,
}

struct Done {
    did: Vec<Did>,
    /// Stopped by hand, or failed.
    trouble: Option<String>,
}

impl Desk {
    fn perform(self, flags: FILEOPERATION_FLAGS, plan: impl FnOnce(&IFileOperation) -> Result<()>) -> Done {
        let log = Log::default();
        let go = || -> Result<bool> {
            unsafe {
                let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                let quiet = if self.quiet { FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI } else { FOFX_SHOWELEVATIONPROMPT };
                op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | flags | quiet)?;
                if self.win != 0 {
                    op.SetOwnerWindow(hwnd(self.win))?;
                }
                let sink: IFileOperationProgressSink = Sink(log.clone()).into();
                op.Advise(&sink)?;
                plan(&op)?;
                op.PerformOperations()?;
                Ok(op.GetAnyOperationsAborted()?.as_bool())
            }
        };
        let trouble = match go() {
            Ok(false) => None,
            Ok(true) => Some(String::new()),
            // What Windows says when somebody presses Cancel.
            Err(e) if [0x8027_0000_u32, 0x8000_4004, 0x8007_04C7].contains(&(e.code().0 as u32)) => Some(String::new()),
            Err(e) => Some(e.message()),
        };
        Done { did: log.take(), trouble }
    }
}

/// Pairs of where things were and are now, of those asked for that got there without taking the place of something.
fn moved(done: &Done, asked: &[PathBuf], before: &HashSet<String>) -> (Vec<(PathBuf, PathBuf)>, usize) {
    let asked: HashSet<String> = asked.iter().map(|p| low(p)).collect();
    let all: Vec<_> = done.did.iter().filter(|d| d.result.is_ok() && asked.contains(&low(&d.from))).filter_map(|d| Some((d.from.clone(), d.to.clone()?))).collect();
    let n = all.len();
    (all.into_iter().filter(|(_, to)| !before.contains(&low(to))).collect(), n)
}

fn said(verb: &str, n: usize, of: usize, trouble: &Option<String>, end: &str) -> String {
    match trouble {
        Some(t) if n == 0 && t.is_empty() => String::new(),
        Some(t) if n == 0 => format!("That did not work. {t}"),
        _ if n == 0 => String::new(),
        _ if n < of => format!("{verb} {n} of {}{end}", count(of, "item", "items")),
        _ => format!("{verb} {}{end}", count(n, "item", "items")),
    }
}
fn some<T>(v: Vec<T>, f: impl FnOnce(Vec<T>) -> Undo) -> Option<Undo> {
    (!v.is_empty()).then(|| f(v))
}

fn copy(desk: Desk, from: &[PathBuf], to: &Path, cut: bool) -> Outcome {
    let home = |p: &PathBuf| p.parent().is_some_and(|d| same(d, to));
    // Something moved to where it is stays as it is.
    let from: Vec<PathBuf> = from.iter().filter(|p| !cut || !home(p)).cloned().collect();
    if from.is_empty() {
        return Outcome::default();
    }
    let before = there([to].into_iter());
    // A copy next to the original gets a name of its own.
    let flags = if !cut && from.iter().any(home) { FOF_RENAMEONCOLLISION } else { FILEOPERATION_FLAGS(0) };
    let done = desk.perform(flags, |op| unsafe {
        let dir = item(to)?;
        for i in from.iter().map(|p| item(p)) {
            if cut {
                op.MoveItem(&i?, &dir, None, None)?;
            } else {
                op.CopyItem(&i?, &dir, None, None)?;
            }
        }
        Ok(())
    });
    let (pairs, n) = moved(&done, &from, &before);
    let made = pairs.iter().map(|p| p.1.clone()).collect();
    let moves = if cut { pairs.clone() } else { vec![] };
    let undo = if cut { some(pairs.into_iter().map(|(was, now)| (now, was)).collect(), Undo::Back) } else { some(pairs.into_iter().map(|p| p.1).collect(), Undo::Recycle) };
    Outcome { text: said(if cut { "Moved" } else { "Copied" }, n, from.len(), &done.trouble, ""), dir: Some(to.into()), made, undo, name_it: false, moves }
}

fn rename(desk: Desk, path: &Path, name: &str) -> Outcome {
    let before = there(path.parent().into_iter());
    let done = desk.perform(FILEOPERATION_FLAGS(0), |op| unsafe { op.RenameItem(&item(path)?, &HSTRING::from(name), None) });
    let (mut pairs, n) = moved(&done, &[path.into()], &HashSet::new());
    let made = pairs.iter().map(|p| p.1.clone()).collect();
    let moves = pairs.clone();
    // Only capitals changed, or the name was free.
    pairs.retain(|(was, now)| same(was, now) || !before.contains(&low(now)));
    let undo = some(pairs.into_iter().map(|(was, now)| (now, was)).collect(), Undo::Back);
    Outcome { text: said("Renamed", n, 1, &done.trouble, ""), dir: path.parent().map(PathBuf::from), made, undo, name_it: false, moves }
}

fn new_folder(desk: Desk, dir: &Path) -> Outcome {
    let done = desk.perform(FOF_RENAMEONCOLLISION, |op| unsafe { op.NewItem(&item(dir)?, FILE_ATTRIBUTE_DIRECTORY.0, w!("New folder"), None, None) });
    let made: Vec<PathBuf> = done.did.iter().filter(|d| d.result.is_ok()).filter_map(|d| d.to.clone()).collect();
    let text = if made.is_empty() { said("", 0, 1, &done.trouble, "") } else { String::new() };
    Outcome { text, dir: Some(dir.into()), name_it: !made.is_empty(), undo: some(made.clone(), Undo::Recycle), made, moves: vec![] }
}

fn new_file(dir: &Path) -> Outcome {
    let name = |n: usize| if n == 1 { "New text file.txt".to_string() } else { format!("New text file ({n}).txt") };
    for p in (1..1000).map(|n| dir.join(name(n))) {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(_) => return Outcome { dir: Some(dir.into()), name_it: true, undo: Some(Undo::Recycle(vec![p.clone()])), made: vec![p], ..Default::default() },
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Outcome { text: format!("No file was made. {e}"), ..Default::default() },
        }
    }
    Outcome::default()
}
/// Something new was made out of files, which stay as they are.
fn made(verb: &str, done: std::result::Result<PathBuf, String>) -> Outcome {
    match done {
        Ok(p) => Outcome {
            text: format!("{verb} \"{}\"", p.file_name().unwrap_or_default().to_string_lossy()),
            dir: p.parent().map(PathBuf::from),
            undo: Some(Undo::Recycle(vec![p.clone()])),
            made: vec![p],
            ..Default::default()
        },
        Err(e) => Outcome { text: format!("That did not work. {e}"), ..Default::default() },
    }
}

fn delete(desk: Desk, paths: &[PathBuf]) -> Outcome {
    // Windows warns before it deletes something for good that the Recycle Bin cannot take.
    let done = desk.perform(FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING, |op| unsafe {
        for p in paths {
            op.DeleteItem(&item(p)?, None)?;
        }
        Ok(())
    });
    let asked: HashSet<String> = paths.iter().map(|p| low(p)).collect();
    let gone: Vec<&Did> = done.did.iter().filter(|d| d.result.is_ok() && asked.contains(&low(&d.from)) && std::fs::symlink_metadata(&d.from).is_err()).collect();
    let bin: Vec<(PathBuf, PathBuf)> = gone.iter().filter_map(|d| Some((d.to.clone()?, d.from.clone()))).collect();
    let text = if bin.len() < gone.len() { said("Deleted", gone.len(), paths.len(), &done.trouble, "") } else { said("Moved", bin.len(), paths.len(), &done.trouble, " to the Recycle Bin") };
    Outcome { text, dir: paths.first().and_then(|p| p.parent()).map(PathBuf::from), undo: some(bin, Undo::Restore), ..Default::default() }
}

/// Have the Recycle Bin put things back, as its own menu does.
fn restore(desk: Desk, what: &[(PathBuf, PathBuf)]) -> Result<()> {
    unsafe {
        let bin: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let all: IEnumShellItems = bin.BindToHandler(None, &BHID_EnumItems)?;
        let mut left: HashSet<String> = what.iter().map(|w| low(&w.0)).collect();
        while !left.is_empty() {
            let mut one = [None];
            if all.Next(&mut one, None).is_err() {
                break;
            }
            let [Some(i)] = one else { break };
            let Ok(p) = i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).map(take) else { continue };
            if !left.remove(&low(Path::new(&p))) {
                continue;
            }
            let menu: IContextMenu = i.BindToHandler(None, &BHID_SFUIObject)?;
            // The verbs are only known once a menu has been filled.
            let m = CreatePopupMenu()?;
            let filled = menu.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL).ok();
            let quiet = if desk.quiet { SEE_MASK_FLAG_NO_UI } else { 0 };
            let c = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, fMask: quiet, hwnd: hwnd(desk.win), lpVerb: s!("undelete"), nShow: SW_SHOWNORMAL.0, ..Default::default() };
            let done = filled.and_then(|_| menu.InvokeCommand(&c));
            let _ = DestroyMenu(m);
            done?;
        }
        Ok(())
    }
}

fn undo(desk: Desk, u: &Undo) -> Outcome {
    match u {
        Undo::Recycle(v) => {
            let there: Vec<PathBuf> = v.iter().filter(|p| p.exists()).cloned().collect();
            let o = delete(desk, &there);
            Outcome { text: if o.undo.is_some() { "Undone. What was new is in the Recycle Bin".into() } else { o.text }, undo: None, ..o }
        }
        Undo::Back(v) => {
            let done = desk.perform(FILEOPERATION_FLAGS(0), |op| unsafe {
                for (now, was) in v {
                    let (Some(dir), Some(name)) = (was.parent(), was.file_name()) else { continue };
                    let name = HSTRING::from(name);
                    if now.parent().is_some_and(|d| same(d, dir)) {
                        op.RenameItem(&item(now)?, &name, None)?;
                    } else {
                        op.MoveItem(&item(now)?, &item(dir)?, &name, None)?;
                    }
                }
                Ok(())
            });
            let back: Vec<PathBuf> = v.iter().filter(|w| w.1.exists()).map(|w| w.1.clone()).collect();
            let moves = v.iter().filter(|w| w.1.exists()).cloned().collect();
            Outcome { moves, ..put_back(back, v.len(), done.trouble) }
        }
        Undo::Restore(v) => {
            let trouble = restore(desk, v).err().map(|e| e.message());
            let back: Vec<PathBuf> = v.iter().filter(|w| w.1.exists()).map(|w| w.1.clone()).collect();
            put_back(back, v.len(), trouble)
        }
    }
}
fn put_back(back: Vec<PathBuf>, of: usize, trouble: Option<String>) -> Outcome {
    let text = if back.len() == of { "Undone".into() } else { said("Put back", back.len(), of, &trouble.or(Some("It is not there any more.".into())), "") };
    Outcome { text, dir: back.first().and_then(|p| p.parent()).map(PathBuf::from), made: back, ..Default::default() }
}

fn run(desk: Desk, job: &Job) -> Outcome {
    let all = |v: &[PathBuf]| v.iter().map(|p| long(p)).collect::<Vec<_>>();
    match job {
        Job::Copy { from, to } => copy(desk, &all(from), &long(to), false),
        Job::Move { from, to, clip } => {
            let o = copy(desk, &all(from), &long(to), true);
            if *clip != 0 && from.iter().all(|p| !p.exists()) {
                clipboard::clear(*clip);
            }
            o
        }
        Job::Rename { path, name } => rename(desk, &long(path), name),
        Job::NewFolder { dir } => new_folder(desk, &long(dir)),
        Job::NewFile { dir } => new_file(&long(dir)),
        Job::Zip { paths } => made("Packed into", crate::pack::zip(&all(paths))),
        Job::Unzip { path } => made("Unpacked into", crate::pack::unzip(&long(path))),
        Job::Delete { paths } => delete(desk, &all(paths)),
        Job::Undo(u) => undo(desk, u),
    }
}

/// Get to work, on a thread of its own. The outcome comes as a message, always.
pub fn start(link: &Link, win: isize, job: Job) {
    let sent = link.clone();
    let work = move || {
        let o = std::panic::catch_unwind(|| unsafe {
            // Windows shows its dialogs from a thread of this kind only.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let o = run(Desk { win, quiet: false }, &job);
            CoUninitialize();
            o
        });
        sent.send(Msg::Done(o.unwrap_or_default()));
    };
    if std::thread::Builder::new().name("files".into()).spawn(work).is_err() {
        link.send(Msg::Done(Outcome { text: "That did not work.".into(), ..Default::default() }));
    }
}

/// What a file or folder may not have in its name.
pub fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A folder that is gone afterwards. Only what is inside is ever touched.
    struct Room(PathBuf);
    impl Room {
        fn new(name: &str) -> Room {
            unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let p = long(&std::env::temp_dir()).join(format!("smooth-explorer-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            for d in ["a", "b"] {
                fs::create_dir_all(p.join(d)).unwrap();
            }
            Room(p)
        }
        fn put(&self, at: &str, text: &str) -> PathBuf {
            let p = self.0.join(at);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            p
        }
        fn read(&self, at: &str) -> Option<String> {
            fs::read_to_string(self.0.join(at)).ok()
        }
    }
    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn act(job: Job) -> Outcome {
        run(Desk { win: 0, quiet: true }, &job)
    }
    fn back(o: &Outcome) -> Outcome {
        act(Job::Undo(o.undo.clone().expect("something to undo")))
    }

    #[test]
    fn copies_and_takes_them_back() {
        let r = Room::new("copy");
        let (x, d) = (r.put("a/x.txt", "x"), r.put("a/dir/deep/y.txt", "y"));
        let dir = d.parent().unwrap().parent().unwrap().to_path_buf();
        let o = act(Job::Copy { from: vec![x.clone(), dir], to: r.0.join("b") });
        assert_eq!((o.text.as_str(), o.made.len()), ("Copied 2 items", 2));
        assert_eq!((r.read("b/x.txt"), r.read("b/dir/deep/y.txt")), (Some("x".into()), Some("y".into())));
        back(&o);
        assert_eq!((r.read("b/x.txt"), r.0.join("b/dir").exists(), r.read("a/x.txt")), (None, false, Some("x".into())));
        // Next to the original.
        let o = act(Job::Copy { from: vec![x], to: r.0.join("a") });
        assert_eq!(o.made.len(), 1);
        assert_eq!(fs::read_to_string(&o.made[0]).unwrap(), "x");
        assert_eq!(r.read("a/x.txt"), Some("x".into()));
        back(&o);
        assert!(!o.made[0].exists() && r.read("a/x.txt").is_some());
    }
    #[test]
    fn undo_never_touches_what_was_there_before() {
        let r = Room::new("merge");
        r.put("b/dir/precious.txt", "keep me");
        r.put("b/x.txt", "old");
        let (n, x) = (r.put("a/dir/new.txt", "new"), r.put("a/x.txt", "new"));
        let o = act(Job::Copy { from: vec![n.parent().unwrap().into(), x], to: r.0.join("b") });
        // Both took the place of something, so neither is taken back.
        assert_eq!(o.undo, None);
        assert_eq!(r.read("b/dir/precious.txt"), Some("keep me".into()));
        assert_eq!(r.read("b/dir/new.txt"), Some("new".into()));
    }
    #[test]
    fn moves_and_renames_both_ways() {
        let r = Room::new("move");
        let x = r.put("a/x.txt", "x");
        let o = act(Job::Move { from: vec![x.clone()], to: r.0.join("b"), clip: 0 });
        assert_eq!((o.text.as_str(), r.read("a/x.txt"), r.read("b/x.txt")), ("Moved 1 item", None, Some("x".into())));
        assert_eq!(back(&o).text, "Undone");
        assert_eq!((r.read("a/x.txt"), r.read("b/x.txt")), (Some("x".into()), None));
        // To where it is already.
        assert_eq!(act(Job::Move { from: vec![x.clone()], to: r.0.join("a"), clip: 0 }).undo, None);
        assert!(x.exists());

        let o = act(Job::Rename { path: x.clone(), name: "żółw 2.md".into() });
        assert_eq!(o.made, [r.0.join("a/żółw 2.md".replace('/', "\\"))]);
        back(&o);
        assert_eq!(r.read("a/x.txt"), Some("x".into()));
        let o = act(Job::Rename { path: x, name: "X.txt".into() });
        assert!(o.undo.is_some());
        assert_eq!(fs::read_dir(r.0.join("a")).unwrap().flatten().next().unwrap().file_name(), "X.txt");
    }
    #[test]
    fn new_folders_never_share_a_name() {
        let r = Room::new("new");
        let make = || act(Job::NewFolder { dir: r.0.join("a") });
        let (one, two) = (make(), make());
        assert!(one.name_it && one.made[0].is_dir() && two.made[0].is_dir());
        assert_ne!(one.made, two.made);
        back(&two);
        assert!(one.made[0].is_dir() && !two.made[0].exists());
    }
    #[test]
    fn new_files_never_share_a_name() {
        let r = Room::new("file");
        let make = || act(Job::NewFile { dir: r.0.join("a") });
        let (one, two) = (make(), make());
        assert!(one.name_it && one.made[0].is_file() && two.made[0].is_file() && one.made != two.made);
        back(&two);
        assert!(one.made[0].is_file() && !two.made[0].exists());
    }
    #[test]
    fn deleted_things_come_back() {
        let r = Room::new("bin");
        let (x, y) = (r.put("a/x.txt", "x"), r.put("a/dir/y.txt", "y"));
        let o = act(Job::Delete { paths: vec![x, y.parent().unwrap().into()] });
        assert_eq!(o.text, "Moved 2 items to the Recycle Bin");
        assert_eq!((r.read("a/x.txt"), r.0.join("a/dir").exists()), (None, false));
        assert_eq!(back(&o).text, "Undone");
        assert_eq!((r.read("a/x.txt"), r.read("a/dir/y.txt")), (Some("x".into()), Some("y".into())));
    }
    #[test]
    fn what_is_missing_is_said() {
        let r = Room::new("missing");
        let o = act(Job::Copy { from: vec![r.0.join("a\\nothing.txt")], to: r.0.join("b") });
        assert!(o.text.starts_with("That did not work."), "{o:?}");
        assert_eq!(o.undo, None);
    }
    #[test]
    fn names() {
        assert_eq!(clean_name("a/b:c?.txt\n"), "abc.txt");
        assert!(same(Path::new("C:\\A\\"), Path::new("c:\\a")));
    }
}

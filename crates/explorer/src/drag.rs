//! Files dragged out of the window and into it. Whoever lets files go here never gets to hear that they were moved:
//! some programs would then delete them, and by that time we have moved them ourselves.
use crate::win::{idle, then};
use smooth_platform::clipboard;
use smooth_platform::util::hwnd;
use std::cell::{Cell, RefCell};
use std::path::{Component, Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    Copy,
    Move,
    /// Only remembered: pinned, or gathered in a workspace.
    Keep,
}
/// What the keys and the other program say about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    pub ctrl: bool,
    pub shift: bool,
    pub copy: bool,
    pub moving: bool,
}

/// The drive a path is on, or the share.
fn volume(p: &Path) -> Option<String> {
    match p.components().next() {
        Some(Component::Prefix(p)) => Some(p.as_os_str().to_string_lossy().to_lowercase()),
        _ => None,
    }
}
/// What letting go of some files over a folder does, by the rules of Explorer: on the same drive they move.
pub fn how(files: &[PathBuf], to: &Path, wish: Wish, loose: bool) -> Option<How> {
    let into_itself = files.iter().any(|f| to.ancestors().any(|a| crate::ops::same(a, f)));
    if files.is_empty() || into_itself {
        return None;
    }
    let moving = wish.moving && loose;
    let near = files.iter().all(|f| volume(f).is_some() && volume(f) == volume(to));
    let how = match (wish.ctrl, wish.shift) {
        (true, false) => wish.copy.then_some(How::Copy),
        (false, true) => moving.then_some(How::Move),
        _ if near && moving => Some(How::Move),
        _ if wish.copy => Some(How::Copy),
        _ => moving.then_some(How::Move),
    }?;
    // Moved to where they are, nothing would happen.
    let home = files.iter().all(|f| f.parent().is_some_and(|d| crate::ops::same(d, to)));
    (how == How::Copy || !home).then_some(how)
}

thread_local! {
    /// The files are our own.
    static OURS: Cell<bool> = const { Cell::new(false) };
    /// Programs that wait to hear that their files are not needed any more.
    static WAITING: RefCell<Vec<IDataObjectAsyncCapability>> = const { RefCell::new(vec![]) };
}

#[implement(IDropTarget)]
struct Target {
    win: isize,
    good: Cell<bool>,
    allowed: Cell<DROPEFFECT>,
    /// Draws the dragged picture under the pointer, as Explorer does.
    helper: Option<IDropTargetHelper>,
}

fn files(d: &IDataObject) -> Vec<PathBuf> {
    let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut m) = d.GetData(&f) else { return vec![] };
        let v = if m.tymed == TYMED_HGLOBAL.0 as u32 { clipboard::all_dropped(HDROP(m.u.hGlobal.0)) } else { vec![] };
        ReleaseStgMedium(&mut m);
        v.into_iter().map(PathBuf::from).collect()
    }
}
fn shown(h: Option<How>, allowed: DROPEFFECT) -> DROPEFFECT {
    match h {
        Some(How::Keep) => [DROPEFFECT_LINK, DROPEFFECT_COPY, DROPEFFECT_MOVE].into_iter().find(|e| allowed.contains(*e)).unwrap_or(DROPEFFECT_NONE),
        Some(How::Copy) => DROPEFFECT_COPY,
        Some(How::Move) => DROPEFFECT_MOVE,
        None => DROPEFFECT_NONE,
    }
}

impl Target {
    fn over(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL) -> DROPEFFECT {
        let mut at = POINT { x: pt.x, y: pt.y };
        let _ = unsafe { ScreenToClient(hwnd(self.win), &mut at) };
        let a = self.allowed.get();
        let wish = Wish { ctrl: keys.contains(MK_CONTROL), shift: keys.contains(MK_SHIFT), copy: a.contains(DROPEFFECT_COPY), moving: a.contains(DROPEFFECT_MOVE) };
        let mut how = None;
        if self.good.get() {
            then(hwnd(self.win), |a| how = a.drag_over(at.x, at.y, wish));
        }
        shown(how, a)
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let v = d.as_ref().map(files).unwrap_or_default();
        self.good.set(!v.is_empty());
        self.allowed.set(unsafe { *out });
        if !v.is_empty() {
            then(hwnd(self.win), |a| a.drag_enter(v));
        }
        let e = self.over(keys, pt);
        unsafe {
            *out = e;
            if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
                let _ = h.DragEnter(hwnd(self.win), d, &POINT { x: pt.x, y: pt.y }, e);
            }
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let e = self.over(keys, pt);
        unsafe {
            *out = e;
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, e);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if let Some(h) = &self.helper {
            let _ = unsafe { h.DragLeave() };
        }
        then(hwnd(self.win), |a| a.drag_end());
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let e = self.over(keys, pt);
        unsafe {
            *out = if e == DROPEFFECT_COPY { e } else { DROPEFFECT_NONE };
            if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
                let _ = h.Drop(d, &POINT { x: pt.x, y: pt.y }, e);
            }
        }
        // The other program may clear its files away as soon as this returns, unless it can be told to wait.
        let theirs = d.as_ref().filter(|_| !OURS.get() && e != DROPEFFECT_NONE);
        let patient = theirs.and_then(|d| d.cast::<IDataObjectAsyncCapability>().ok()).filter(|a| unsafe { a.GetAsyncMode().is_ok_and(|b| b.as_bool()) && a.StartOperation(None).is_ok() });
        let wait = theirs.is_some() && patient.is_none();
        WAITING.with(|w| w.borrow_mut().extend(patient));
        then(hwnd(self.win), |a| a.drag_drop());
        if wait {
            unsafe { until_idle() };
        }
        Ok(())
    }
}

/// Go on living until the files are where they belong.
unsafe fn until_idle() {
    let mut m = MSG::default();
    while !idle() {
        unsafe {
            if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                PostQuitMessage(0);
                return;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
/// All work is done, so other programs may have their files back.
pub fn let_go() {
    for a in WAITING.take() {
        let _ = unsafe { a.EndOperation(S_OK, None, DROPEFFECT_NONE.0) };
    }
}

fn target(win: isize) -> IDropTarget {
    let helper = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok() };
    Target { win, good: Cell::new(false), allowed: Cell::new(DROPEFFECT_NONE), helper }.into()
}
/// Let files be dropped on the window.
pub fn accept(win: isize) {
    let _ = unsafe { RegisterDragDrop(hwnd(win), &target(win)) };
}
pub fn refuse(win: isize) {
    let _ = unsafe { RevokeDragDrop(hwnd(win)) };
}

/// The same object Explorer would drag, so that every program knows what to do with it.
fn data(f: &[String]) -> Result<IDataObject> {
    unsafe {
        let ids: Vec<_> = f.iter().map(|p| ILCreateFromPathW(&HSTRING::from(p)) as *const Common::ITEMIDLIST).filter(|p| !p.is_null()).collect();
        if ids.is_empty() {
            return Err(E_FAIL.into());
        }
        let all = SHCreateShellItemArrayFromIDLists(&ids);
        ids.iter().for_each(|p| ILFree(Some(*p)));
        all?.BindToHandler(None, &BHID_DataObject)
    }
}
/// Drag files until the button is let go. Windows runs a loop of its own meanwhile, in which our window lives on.
pub fn start(win: isize, f: &[String], loose: bool) {
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        let Ok(d) = data(f) else { return };
        // Let go already: they would fall on whatever is under the pointer.
        if GetAsyncKeyState(button.0 as i32) >= 0 {
            return;
        }
        let allowed = if loose { DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK } else { DROPEFFECT_COPY | DROPEFFECT_LINK };
        OURS.set(true);
        // If a program asks us to delete what it took, we do not: a file too many beats one too few.
        let _ = SHDoDragDrop(Some(hwnd(win)), &d, None, allowed);
        OURS.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: Wish = Wish { ctrl: false, shift: false, copy: true, moving: true };
    fn f(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }
    #[test]
    fn the_rules_of_explorer() {
        let v = f(&["C:\\a\\x.txt", "C:\\a\\dir"]);
        let at = |to: &str, w: Wish| how(&v, Path::new(to), w, true);
        assert_eq!(at("c:\\b", ANY), Some(How::Move));
        assert_eq!(at("D:\\b", ANY), Some(How::Copy));
        assert_eq!(at("C:\\b", Wish { ctrl: true, ..ANY }), Some(How::Copy));
        assert_eq!(at("D:\\b", Wish { shift: true, ..ANY }), Some(How::Move));
        // Where they are already, only a copy makes sense.
        assert_eq!(at("C:\\a", ANY), None);
        assert_eq!(at("C:\\a", Wish { ctrl: true, ..ANY }), Some(How::Copy));
        // A folder cannot go into itself.
        assert_eq!(at("C:\\A\\DIR", ANY), None);
        assert_eq!(at("C:\\a\\dir\\deep", Wish { ctrl: true, ..ANY }), None);
        assert_eq!(at("C:\\a\\dir2", ANY), Some(How::Move));
        // The other program has a say, and so have folders Windows needs.
        assert_eq!(at("C:\\b", Wish { moving: false, ..ANY }), Some(How::Copy));
        assert_eq!(at("C:\\b", Wish { copy: false, moving: false, ..ANY }), None);
        assert_eq!(how(&v, Path::new("C:\\b"), ANY, false), Some(How::Copy));
        assert_eq!(how(&v, Path::new("C:\\b"), Wish { shift: true, ..ANY }, false), None);
        assert_eq!(how(&f(&["\\\\pc\\one\\x"]), Path::new("\\\\pc\\two"), ANY, true), Some(How::Copy));
    }
    #[test]
    fn what_is_dragged_names_all_files() {
        let _ = unsafe { OleInitialize(None) };
        let d = crate::ops::long(&std::env::temp_dir()).join(format!("smooth-explorer-drag-{}", std::process::id()));
        std::fs::create_dir_all(d.join("one")).unwrap();
        let v = [d.join("one"), d.join("one\\żółw.txt"), d.join("x.txt")];
        v[1..].iter().for_each(|p| std::fs::write(p, "x").unwrap());
        // From different folders, as in the gallery.
        let o = data(&v.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>()).unwrap();
        let got: std::collections::BTreeSet<_> = files(&o).into_iter().collect();
        drop(o);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(got, v.into_iter().collect());
    }
}

//! Being the explorer that opens when something else opens a folder. All of it is written for this user only, next to
//! what Windows has, and taking it out again leaves Windows as it was.
use smooth_platform::apps::write_link;
use smooth_platform::util;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;

const NAME: &str = "Smooth File Explorer";
/// The program without its ending.
const STEM: &str = "smooth-file-explorer";
const NOTE: &str = "SmoothFileExplorer.md";
/// What it was called before: name, program, kind of note. Those traces go when the new name moves in.
const OLD: [(&str, &str, &str); 2] = [("Smooth Explorer", "smooth-files", "SmoothExplorer.md"), ("Isles", "isles", "Isles.md")];
/// File Explorer itself: Win+E, its icon, and `explorer.exe` without a folder.
const NEW_WINDOW: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";

/// Keys of ours, whose whole contents go when we do.
fn ours() -> Vec<String> {
    let mut v: Vec<String> = ["Directory", "Drive"].iter().map(|c| format!(r"{c}\shell\open")).collect();
    v.extend([NEW_WINDOW.into(), NOTE.into()]);
    v
}
/// Every value to write: key, name, contents.
fn values(exe: &str) -> Vec<(String, &'static str, String)> {
    let with = format!("\"{exe}\" \"%1\"");
    let mut v = vec![];
    for c in ["Directory", "Drive"] {
        // Windows says "none" here, and then asks what is known about folders of every kind.
        v.push((format!(r"{c}\shell"), "", "open".into()));
        v.push((format!(r"{c}\shell\open"), "", format!("Open in {NAME}")));
        v.push((format!(r"{c}\shell\open\command"), "", with.clone()));
    }
    // Win+E asks for the first, "File Explorer" on a taskbar or in Start for the second.
    for verb in ["opennewwindow", "open"] {
        let key = format!(r"{NEW_WINDOW}\shell\{verb}\command");
        v.push((key.clone(), "", format!("\"{exe}\"")));
        // Without this, Windows asks its own program first.
        v.push((key, "DelegateExecute", String::new()));
    }
    v.push((NOTE.into(), "", "Markdown note".into()));
    v.push((format!(r"{NOTE}\DefaultIcon"), "", format!("\"{exe}\",0")));
    v.push((format!(r"{NOTE}\shell\open\command"), "", with));
    v.push((r".md\OpenWithProgids".into(), NOTE, String::new()));
    v
}

/// Writes below a key of this user, so that the tests can use one of their own.
fn write(base: &str, exe: &str) -> Result<()> {
    values(exe).iter().try_for_each(|(k, n, v)| util::reg_set_text(HKEY_CURRENT_USER, &format!(r"{base}\{k}"), n, v))
}
fn remove(base: &str) {
    for k in ours() {
        util::reg_delete_tree(HKEY_CURRENT_USER, &format!(r"{base}\{k}"));
    }
    for c in ["Directory", "Drive"] {
        let key = format!(r"{base}\{c}\shell");
        // Somebody else's choice stays.
        if util::reg_text(HKEY_CURRENT_USER, &key, "").as_deref() == Some("open") {
            util::reg_delete(HKEY_CURRENT_USER, &key, "");
        }
    }
    util::reg_delete(HKEY_CURRENT_USER, &format!(r"{base}\.md\OpenWithProgids"), NOTE);
}
/// The kinds of note there were under the old names. The keys for folders are the same ones, and have been written over.
fn remove_old(base: &str) {
    for (_, _, note) in OLD {
        util::reg_delete_tree(HKEY_CURRENT_USER, &format!(r"{base}\{note}"));
        util::reg_delete(HKEY_CURRENT_USER, &format!(r"{base}\.md\OpenWithProgids"), note);
    }
}
fn is_ours(command: &str) -> bool {
    let c = command.to_lowercase();
    OLD.iter().map(|o| o.1).chain([STEM]).any(|e| c.contains(&format!(r"\{e}.exe")))
}
const CLASSES: &str = r"Software\Classes";

/// Whether folders open here.
pub fn is_default() -> bool {
    util::reg_text(HKEY_CURRENT_USER, &format!(r"{CLASSES}\Directory\shell\open\command"), "").is_some_and(|c| is_ours(&c))
}
pub fn set_default(on: bool) -> Result<()> {
    if on {
        // Another program may have a say already. It would not get it back, so it is left alone.
        let key = format!(r"{CLASSES}\Directory\shell\open\command");
        if util::reg_text(HKEY_CURRENT_USER, &key, "").is_some() && !is_default() {
            return Err(Error::new(E_ACCESSDENIED, "Another program opens folders already."));
        }
        // From where it stays, not from where it was built.
        let exe = install()?;
        write(CLASSES, &exe.to_string_lossy()).inspect_err(|_| remove(CLASSES))?;
        remove_old(CLASSES);
        uninstall_old();
    } else if is_default() {
        remove(CLASSES);
        remove_old(CLASSES);
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

fn home(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs").join(name))
}
fn shortcut(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Start Menu\Programs").join(format!("{name}.lnk")))
}
/// Only what was put there by us. A window that is still open keeps its program, and then the folder stays too.
fn uninstall_old() {
    for (name, stem, _) in OLD {
        if let Some(l) = shortcut(name) {
            let _ = std::fs::remove_file(l);
        }
        if let Some(d) = home(name) {
            let _ = std::fs::remove_file(d.join(format!("{stem}.exe")));
            set_aside(&d, stem);
            let _ = std::fs::remove_dir(d);
        }
    }
}
/// A free name for the program that is replaced. Windows that are open since earlier versions keep theirs until they close.
fn set_aside(dir: &std::path::Path, stem: &str) -> PathBuf {
    let names = || std::iter::once(String::new()).chain((2..100).map(|n| n.to_string())).map(|n| dir.join(format!("{stem}.old{n}.exe")));
    names().for_each(|p| _ = std::fs::remove_file(p));
    names().find(|p| !p.exists()).unwrap_or_else(|| dir.join(format!("{stem}.old.exe")))
}
/// Copy the program to where programs of this user live, and tell Start about it.
fn install() -> Result<PathBuf> {
    let gone = || Error::from(E_FAIL);
    let (me, dir) = (std::env::current_exe().map_err(Error::from)?, home(NAME).ok_or_else(gone)?);
    let to = dir.join(format!("{STEM}.exe"));
    if !crate::ops::same(&me, &to) {
        std::fs::create_dir_all(&dir).map_err(Error::from)?;
        // A program that runs can be renamed, but not replaced.
        let old = set_aside(&dir, STEM);
        if std::fs::exists(&to).unwrap_or(false) {
            std::fs::rename(&to, &old).map_err(Error::from)?;
        }
        if let Err(e) = std::fs::copy(&me, &to) {
            let _ = std::fs::rename(&old, &to);
            return Err(e.into());
        }
        let _ = std::fs::remove_file(&old);
    }
    if let Some(l) = shortcut(NAME) {
        write_link(&l, &to.to_string_lossy(), "", "Files and notes")?;
    }
    Ok(to)
}

/// What to show for the arguments: a folder, or a file in its folder. Windows' own way of asking works too.
pub fn wish(args: &[String]) -> Option<String> {
    let all = args.join(" ");
    let low = all.to_lowercase();
    let p = ["/select,", "--select "].iter().find(|s| low.starts_with(**s)).map_or(all.as_str(), |s| &all[s.len()..]);
    // `"C:\"` arrives with its last quote, since the slash before it was taken for its own.
    let p = p.trim().trim_matches('"').trim();
    (!p.is_empty()).then(|| p.to_string())
}

/// Commands without a window. `None` if there is none in the arguments.
pub fn command(args: &[String]) -> Option<Result<()>> {
    let on = match args.first()?.as_str() {
        "--default" => true,
        "--no-default" => false,
        _ => return None,
    };
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    Some(set_default(on))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_written_goes_again() {
        let base = format!(r"Software\SmoothFileExplorerTest{}", std::process::id());
        let read = |k: &str, n: &str| util::reg_text(HKEY_CURRENT_USER, &format!(r"{base}\{k}"), n);
        util::reg_set_text(HKEY_CURRENT_USER, &format!(r"{base}\.md\OpenWithProgids"), "VSCode.md", "x").unwrap();
        util::reg_set_text(HKEY_CURRENT_USER, &format!(r"{base}\Directory\shell\git"), "", "Git").unwrap();
        // As it was left by the names before.
        for (_, _, note) in OLD {
            util::reg_set_text(HKEY_CURRENT_USER, &format!(r"{base}\.md\OpenWithProgids"), note, "").unwrap();
            util::reg_set_text(HKEY_CURRENT_USER, &format!(r"{base}\{note}\shell\open\command"), "", "x").unwrap();
        }
        write(&base, r"C:\p\smooth-file-explorer.exe").unwrap();
        assert_eq!(read(r"Directory\shell\open\command", "").as_deref(), Some(r#""C:\p\smooth-file-explorer.exe" "%1""#));
        assert_eq!(read(r"Drive\shell", "").as_deref(), Some("open"));
        remove_old(&base);
        for (_, _, note) in OLD {
            assert_eq!(read(r".md\OpenWithProgids", note), None);
            assert_eq!(read(&format!(r"{note}\shell\open\command"), ""), None);
        }
        assert_eq!(read(r".md\OpenWithProgids", NOTE).as_deref(), Some(""));
        remove(&base);
        for (k, n, _) in values("") {
            assert_eq!(read(&k, n), None, "{k} {n}");
        }
        // What others wrote is still there.
        assert_eq!(read(r"Directory\shell\git", "").as_deref(), Some("Git"));
        assert_eq!(read(r".md\OpenWithProgids", "VSCode.md").as_deref(), Some("x"));
        util::reg_delete_tree(HKEY_CURRENT_USER, &base);
    }
    #[test]
    fn knows_itself_by_every_name() {
        assert!(is_ours(r#""C:\p\Smooth File Explorer\smooth-file-explorer.exe" "%1""#));
        assert!(is_ours(r#""C:\p\Isles\isles.exe" "%1""#));
        assert!(is_ours(r#""C:\p\Smooth Explorer\smooth-files.exe" "%1""#));
        assert!(!is_ours(r#""C:\p\Files\files.exe" "%1""#));
    }
    #[test]
    fn arguments() {
        let w = |a: &[&str]| wish(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(w(&[]), None);
        assert_eq!(w(&["C:\""]).as_deref(), Some("C:"));
        assert_eq!(w(&["C:\\My", "files"]).as_deref(), Some("C:\\My files"));
        assert_eq!(w(&["/select,C:\\a.txt"]).as_deref(), Some("C:\\a.txt"));
        assert_eq!(w(&["--select", "C:\\a.txt"]).as_deref(), Some("C:\\a.txt"));
    }
    #[test]
    fn old_programs_in_use_stay() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("smooth-explorer-aside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x.old2.exe"), "").unwrap();
        let used = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(dir.join("x.old.exe")).unwrap();
        assert_eq!(set_aside(&dir, "x"), dir.join("x.old2.exe"));
        assert!(!dir.join("x.old2.exe").exists());
        drop(used);
        assert_eq!(set_aside(&dir, "x"), dir.join("x.old.exe"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

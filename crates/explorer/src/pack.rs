//! ZIP files and other archives, with the `tar` that is part of Windows. It never writes outside of the folder it is given.
use crate::ops::{clean_name, same};
use smooth_platform::util;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ENDINGS: [&str; 10] = [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".zip", ".7z", ".rar", ".tar", ".tgz", ".txz"];

/// The name of an archive without its ending. `None` if it is no archive.
pub fn stem(p: &Path) -> Option<String> {
    let name = p.file_name()?.to_string_lossy();
    let low = name.to_lowercase();
    let end = ENDINGS.iter().find(|e| low.ends_with(**e))?;
    // Lower case may be longer for some letters, but never for these.
    let stem = name.get(..name.len() - end.len())?.trim_end_matches(['.', ' ']);
    (!stem.is_empty()).then(|| stem.to_string())
}
/// The folder all of them are in.
pub fn home(paths: &[PathBuf]) -> Option<PathBuf> {
    let dir = paths.first()?.parent()?;
    paths.iter().all(|p| p.parent().is_some_and(|d| same(d, dir))).then(|| dir.into())
}
fn free(dir: &Path, stem: &str, end: &str) -> PathBuf {
    (1..).map(|n| dir.join(if n == 1 { format!("{stem}{end}") } else { format!("{stem} ({n}){end}") })).find(|p| std::fs::symlink_metadata(p).is_err()).unwrap_or_default()
}

fn tar(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<(), String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    // The one of Windows, and not another that is called the same.
    let exe = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\tar.exe");
    let out = Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::null()).creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let say = String::from_utf8_lossy(&out.stderr);
    if say.to_lowercase().contains("passphrase") {
        return Err("It is locked with a password.".into());
    }
    let first = say.lines().next().unwrap_or_default().trim_start_matches("tar.exe: ").trim().to_string();
    Err(if first.is_empty() { "Windows does not say why.".into() } else { first })
}

pub fn zip(paths: &[PathBuf]) -> Result<PathBuf, String> {
    let dir = home(paths).ok_or("These are in different folders.")?;
    let name = match paths {
        [one] if one.is_dir() => one.file_name(),
        [one] => one.file_stem(),
        _ => dir.file_name(),
    };
    let to = free(&dir, &name.map_or("Archive".into(), |n| clean_name(&n.to_string_lossy())), ".zip");
    let mut args: Vec<std::ffi::OsString> = ["-c", "--format", "zip", "--options", "zip:hdrcharset=UTF-8", "-f"].map(Into::into).into();
    args.extend([to.clone().into(), "-C".into(), dir.into(), "--".into()]);
    for p in paths {
        let n = p.file_name().ok_or("This has no name.")?.to_os_string();
        // A name that begins with this would mean something else.
        let odd = n.to_string_lossy().starts_with(['@', '-']);
        args.push(if odd { Path::new(".").join(n).into() } else { n });
    }
    tar(args).map(|_| to.clone()).inspect_err(|_| {
        let _ = std::fs::remove_file(&to);
    })
}

/// Into a new folder next to the archive.
pub fn unzip(p: &Path) -> Result<PathBuf, String> {
    let dir = p.parent().ok_or("This has no folder.")?;
    let to = free(dir, &stem(p).ok_or("This is not an archive.")?, "");
    std::fs::create_dir(&to).map_err(|e| e.to_string())?;
    if let Err(e) = tar(["-x".into(), "-f".into(), p.into(), "-C".into(), to.clone().into()]) {
        // It is new, so there is nothing in it that was there before.
        let _ = std::fs::remove_dir_all(&to);
        return Err(e);
    }
    mark(p, &to);
    Ok(to)
}
/// What came from the internet still says so afterwards, and Windows still warns before it runs.
fn mark(from: &Path, dir: &Path) {
    let zone = |p: &Path| {
        let mut n = p.as_os_str().to_os_string();
        n.push(":Zone.Identifier");
        PathBuf::from(n)
    };
    let Ok(mark) = std::fs::read(zone(from)) else { return };
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            match f.file_type() {
                Ok(t) if t.is_dir() => todo.push(f.path()),
                Ok(t) if t.is_file() => _ = std::fs::write(zone(&f.path()), &mark),
                _ => {}
            }
        }
    }
}

/// A window to type commands in, in a folder.
pub fn terminal(dir: &str) -> bool {
    // A backslash before the last quote would belong to it, and a semicolon begins another command.
    let d = format!("{}{}", dir, if dir.ends_with('\\') { "." } else { "" });
    util::run("wt.exe", &format!("-d \"{}\"", d.replace(';', "\\;")), false)
        || util::run("powershell.exe", &format!("-NoExit -Command \"Set-Location -LiteralPath '{}'\"", dir.replace('\'', "''")), false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn archives_are_told_by_their_names() {
        let s = |n: &str| stem(Path::new(n));
        assert_eq!((s("C:\\a\\x.ZIP").as_deref(), s("C:\\a\\x.y.tar.gz").as_deref()), (Some("x"), Some("x.y")));
        assert_eq!((s("C:\\a\\x.txt"), s("C:\\a\\.zip"), s("C:\\")), (None, None, None));
        let p = |v: &[&str]| home(&v.iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!(p(&["C:\\a\\x", "C:\\A\\y"]), Some("C:\\a".into()));
        assert_eq!(p(&["C:\\a\\x", "C:\\b\\y"]), None);
    }
    #[test]
    fn what_is_packed_comes_out_the_same() {
        let r = std::env::temp_dir().join(format!("smooth-explorer-pack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(r.join("one/deep")).unwrap();
        fs::write(r.join("one/deep/żółw 1.txt"), "deep").unwrap();
        fs::write(r.join("@odd.txt"), "odd").unwrap();
        fs::write(r.join("-x.txt"), "x").unwrap();
        let all = ["one", "@odd.txt", "-x.txt"].map(|n| r.join(n));
        let z = zip(&all).unwrap();
        assert!(z.file_name().unwrap().to_string_lossy().starts_with("smooth-explorer-pack"));
        // One more never takes the place of the first.
        assert_ne!(zip(&all).unwrap(), z);
        fs::write(format!("{}:Zone.Identifier", z.display()), "[ZoneTransfer]\r\nZoneId=3").unwrap();
        let out = unzip(&z).unwrap();
        assert_eq!(fs::read_to_string(out.join("one/deep/żółw 1.txt")).unwrap(), "deep");
        assert_eq!((fs::read_to_string(out.join("@odd.txt")).unwrap(), fs::read_to_string(out.join("-x.txt")).unwrap()), ("odd".into(), "x".into()));
        assert!(fs::read_to_string(format!("{}:Zone.Identifier", out.join("@odd.txt").display())).unwrap().contains("ZoneId=3"));
        // Nothing stays of what could not be opened.
        fs::write(r.join("bad.zip"), "no archive").unwrap();
        assert!(unzip(&r.join("bad.zip")).is_err() && !r.join("bad").exists());
        fs::remove_dir_all(&r).unwrap();
    }
}

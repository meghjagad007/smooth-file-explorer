//! Looking into a file without opening it: its text, its pages, or a player for it.
use crate::disk::{Link, Msg};
use crate::hunt::{Turn, AWAY};
use crate::model::Entry;
use crate::note::{is_note, Note};
use smooth_platform::image::{self, Pixels};
use smooth_platform::util::thread;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Data::Pdf::*;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::MediaPlayer;
use windows::Storage::StorageFile;
use windows::Storage::Streams::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Note,
    Text,
    Pdf,
    Film,
    Sound,
}

pub fn kind(e: &Entry) -> Option<Kind> {
    const FILMS: [&str; 7] = ["mp4", "mov", "mkv", "webm", "avi", "wmv", "m4v"];
    const SOUNDS: [&str; 8] = ["mp3", "wav", "flac", "m4a", "aac", "ogg", "wma", "opus"];
    const TEXTS: [&str; 76] = [
        "txt",
        "log",
        "csv",
        "tsv",
        "json",
        "jsonc",
        "json5",
        "toml",
        "yaml",
        "yml",
        "ini",
        "cfg",
        "conf",
        "env",
        "xml",
        "html",
        "htm",
        "css",
        "scss",
        "less",
        "js",
        "mjs",
        "cjs",
        "jsx",
        "ts",
        "tsx",
        "vue",
        "svelte",
        "rs",
        "py",
        "rb",
        "go",
        "java",
        "kt",
        "kts",
        "swift",
        "c",
        "h",
        "cc",
        "cpp",
        "hpp",
        "cxx",
        "cs",
        "fs",
        "php",
        "pl",
        "lua",
        "r",
        "jl",
        "dart",
        "scala",
        "zig",
        "sql",
        "sh",
        "bash",
        "zsh",
        "fish",
        "ps1",
        "psm1",
        "bat",
        "cmd",
        "gd",
        "glsl",
        "hlsl",
        "wgsl",
        "usf",
        "ush",
        "tex",
        "rst",
        "srt",
        "vtt",
        "diff",
        "patch",
        "lock",
        "gitignore",
        "uproject",
    ];
    const NAMES: [&str; 8] = ["license", "makefile", "dockerfile", "readme", "changelog", "authors", ".gitignore", ".gitattributes"];
    if e.dir || e.gone {
        return None;
    }
    let ext = e.ext();
    let is = |l: &[&str]| l.contains(&ext.as_str());
    match () {
        _ if is_note(&e.path) => Some(Kind::Note),
        _ if ext == "pdf" => Some(Kind::Pdf),
        _ if is(&FILMS) => Some(Kind::Film),
        _ if is(&SOUNDS) => Some(Kind::Sound),
        _ if is(&TEXTS) || NAMES.contains(&e.name.to_lowercase().as_str()) => Some(Kind::Text),
        _ => None,
    }
}

/// What was seen of a file.
pub enum Seen {
    /// Its text, and whether there is more of it.
    Text(String, bool),
    /// The next of its pages, and how many there are.
    Sheet(Pixels, u32),
}

/// Read a file as far as it is shown.
pub fn look(link: &Link, turn: &Turn, kind: Kind, path: PathBuf, modified: i64) {
    let (link, turn, no) = (link.clone(), turn.clone(), turn.next());
    thread("look", move || {
        let say = |s| link.send(Msg::Peek(path.clone(), modified, s));
        if std::fs::metadata(&path).is_ok_and(|m| m.file_attributes() & AWAY != 0) {
            return say(Err("This file is not on this PC yet. Open it to fetch it.".into()));
        }
        match kind {
            Kind::Note => say(Note::read(&path).map(|n| Seen::Text(n.text(), false))),
            Kind::Pdf => {
                if let Err(e) = pages(&path, &mut |p, of| {
                    say(Ok(Seen::Sheet(p, of)));
                    turn.is(no)
                }) {
                    // What Windows says about a password.
                    const LOCKED: HRESULT = HRESULT(0x8007052B_u32 as i32);
                    say(Err(if e.code() == LOCKED { "This file asks for a password. Open it to give it.".into() } else { "The pages of this file cannot be shown.".into() }));
                }
            }
            _ => say(text(&path)),
        }
    });
}

fn text(path: &Path) -> std::result::Result<Seen, String> {
    const MOST: u64 = 64 << 10;
    let mut b = vec![];
    let all = std::fs::File::open(path).and_then(|f| {
        let all = f.metadata()?.len();
        f.take(MOST).read_to_end(&mut b)?;
        Ok(all)
    });
    let all = all.map_err(|e| e.to_string())?;
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| f(*c)).collect::<Vec<_>>());
    let s = match &b[..] {
        [0xff, 0xfe, r @ ..] => wide(r, u16::from_le_bytes),
        [0xfe, 0xff, r @ ..] => wide(r, u16::from_be_bytes),
        r if r.contains(&0) => return Err("This file is not text.".into()),
        r => String::from_utf8_lossy(r.strip_prefix(b"\xef\xbb\xbf").unwrap_or(r)).into_owned(),
    };
    Ok(Seen::Text(s, all > MOST))
}

fn file(path: &Path) -> Result<StorageFile> {
    StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()
}
/// The first pages, one after the other, until `each` has enough.
fn pages(path: &Path, each: &mut dyn FnMut(Pixels, u32) -> bool) -> Result<()> {
    const WIDE: u32 = 900;
    let doc = PdfDocument::LoadFromFileAsync(&file(path)?)?.join()?;
    let of = doc.PageCount()?;
    for i in 0..of.min(crate::view::SHEETS) {
        let page = doc.GetPage(i)?;
        let o = PdfPageRenderOptions::new()?;
        // It counts in units of the screen, and pictures in pixels.
        o.SetDestinationWidth(WIDE * 96 / unsafe { GetDpiForSystem() }.max(96))?;
        let to = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&to, &o)?.join()?;
        let n = to.Size()? as u32;
        let r = DataReader::CreateDataReader(&to.GetInputStreamAt(0)?)?;
        r.LoadAsync(n)?.join()?;
        let mut b = vec![0; n as usize];
        r.ReadBytes(&mut b)?;
        if !each(image::decode(&b, 0)?, of) {
            break;
        }
    }
    Ok(())
}

/// Get a film or a piece of music ready.
pub fn player(link: &Link, path: PathBuf) {
    let link = link.clone();
    thread("player", move || {
        let made = || -> Result<MediaPlayer> {
            let p = MediaPlayer::new()?;
            // The keys for music stay with whatever plays music.
            p.CommandManager()?.SetIsEnabled(false)?;
            p.SetSource(&MediaSource::CreateFromStorageFile(&file(&path)?)?)?;
            Ok(p)
        };
        let p = made().map_err(|e| e.message().to_string());
        link.send(Msg::Player(path, p));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_in_any_dress() {
        let f = std::env::temp_dir().join(format!("smooth-explorer-look-{}.txt", std::process::id()));
        let see = |b: &[u8]| {
            std::fs::write(&f, b).unwrap();
            match text(&f) {
                Ok(Seen::Text(s, more)) => (s, more),
                _ => ("?".into(), false),
            }
        };
        assert_eq!(see("żółw".as_bytes()), ("żółw".into(), false));
        assert_eq!(see(b"\xef\xbb\xbfa"), ("a".into(), false));
        assert_eq!(see(b"\xff\xfea\0b\0"), ("ab".into(), false));
        assert_eq!(see(b"PK\0\0"), ("?".into(), false));
        assert!(see(&vec![b'a'; 70_000]).1);
        std::fs::remove_file(&f).unwrap();
    }
    /// The smallest file with two pages that Windows reads.
    #[test]
    fn pages_of_a_pdf() {
        let mut s = String::from("%PDF-1.4\n");
        let mut at = vec![];
        for (i, o) in
            ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>", "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>", "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>"]
                .iter()
                .enumerate()
        {
            at.push(s.len());
            s += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        let x = s.len();
        s += "xref\n0 5\n0000000000 65535 f \n";
        at.iter().for_each(|a| s += &format!("{a:010} 00000 n \n"));
        s += &format!("trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n{x}\n%%EOF\n");
        let f = std::env::temp_dir().join(format!("smooth-explorer-look-{}.pdf", std::process::id()));
        std::fs::write(&f, s).unwrap();
        let mut seen = vec![];
        let done = pages(&f, &mut |p, of| {
            seen.push((p.w, p.h, of));
            true
        });
        std::fs::remove_file(&f).unwrap();
        done.unwrap();
        assert!(seen.len() == 2 && seen.iter().all(|s| s.2 == 2 && s.0.abs_diff(900) < 3 && s.1.abs_diff(1350) < 4), "{seen:?}");
    }
}

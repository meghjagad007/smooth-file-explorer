//! Finding files: in the folders below one, and anywhere by a few letters. Nothing is kept from one time to the next.
use crate::disk::{entry, kinds, one, Kinds, Link, Msg};
use crate::model::Entry;
use crate::note::is_note;
use crate::shelf::Item;
use smooth_core::search::score;
use smooth_platform::util::thread;
use smooth_platform::{apps, files};
use std::collections::VecDeque;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A number for every question. A thread whose number is not the last one any more stops.
#[derive(Clone, Default)]
pub struct Turn(Arc<AtomicU64>);
impl Turn {
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, Relaxed) + 1
    }
    pub fn is(&self, n: u64) -> bool {
        self.0.load(Relaxed) == n
    }
}

/// Where to look.
pub enum Where {
    /// Below these. What is right in the first of them is known already, if it says so.
    Below(Vec<PathBuf>, bool),
    /// Everywhere Windows keeps an index of.
    Everywhere,
}

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
/// A link to somewhere else, which could lead around in circles.
const ELSEWHERE: u32 = 0x400;
/// Only the name is on this disk. Reading the file would fetch it.
pub const AWAY: u32 = 0x1000 | 0x40_0000;

/// Folders that programs fill, with thousands of files nobody wrote.
fn made(name: &str) -> bool {
    matches!(name, "node_modules" | "target" | "__pycache__" | "$RECYCLE.BIN" | "System Volume Information") || name.starts_with('.')
}

/// Everything below some folders, the near before the far. `each` says whether to go on.
fn walk(roots: &[PathBuf], hidden: bool, mut each: impl FnMut(&std::fs::DirEntry, &std::fs::Metadata, &Path, bool) -> bool) {
    let mut todo: VecDeque<(PathBuf, usize)> = roots.iter().cloned().enumerate().map(|(i, p)| (p, i)).collect();
    let near = roots.len();
    let mut seen = 0;
    while let Some((dir, root)) = todo.pop_front() {
        seen += 1;
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let Ok(m) = f.metadata() else { continue };
            let a = m.file_attributes();
            if a & HIDDEN != 0 && (!hidden || a & SYSTEM != 0) {
                continue;
            }
            let under = dir.strip_prefix(&roots[root]).unwrap_or(&dir);
            if !each(&f, &m, under, seen <= near) {
                return;
            }
            if m.is_dir() && a & ELSEWHERE == 0 && !made(&f.file_name().to_string_lossy()) {
                todo.push_back((f.path(), root));
            }
        }
    }
}

/// The line of a note that has these words in it.
fn says(path: &Path, low: &str) -> Option<String> {
    let b = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&b);
    let line = text.lines().find(|l| l.to_lowercase().contains(low))?.trim();
    // Begin where the words are, if they are far from the beginning.
    let at = line.to_lowercase().find(low).unwrap_or(0);
    let from = line.char_indices().map(|c| c.0).take_while(|c| *c <= at).collect::<Vec<_>>();
    let start = if from.len() > 40 { from[from.len() - 20] } else { 0 };
    Some(line[start..].chars().take(160).collect())
}

/// Look for a name, and for words inside of notes. What there is comes in portions.
pub fn search(link: &Link, turn: &Turn, at: Where, query: String, hidden: bool) -> u64 {
    let (link, turn, no) = (link.clone(), turn.clone(), turn.next());
    thread("search", move || {
        let mut out = Portions { link: &link, no, all: 0, now: vec![], since: Instant::now() };
        let mut kinds = kinds();
        match at {
            Where::Everywhere => {
                let mut hits = files::search(&query, 120).unwrap_or_default();
                if turn.is(no) {
                    hits.extend(files::elsewhere(&query, 60));
                }
                out.now = hits.into_iter().filter_map(|h| found(one(None, h.path.into(), &mut kinds)?)).collect();
            }
            Where::Below(roots, known) => {
                const MOST: usize = 1000;
                let low = query.trim().to_lowercase();
                walk(&roots, hidden, |f, m, under, first| {
                    let name = f.file_name().to_string_lossy().into_owned();
                    let named = score(&query, &name).is_some();
                    if !named || !(first && known) {
                        let read = !named && low.chars().count() >= 3 && m.is_file() && m.file_attributes() & AWAY == 0 && m.len() <= crate::note::MOST && is_note(Path::new(&name));
                        let said = if read { says(&f.path(), &low) } else { None };
                        if named || said.is_some() {
                            let e = entry(name, f.path(), m, &mut kinds);
                            out.add(Entry { under: under.to_string_lossy().into_owned(), said: said.unwrap_or_default(), found: true, ..e });
                        }
                    }
                    turn.is(no) && out.all < MOST
                });
            }
        }
        out.send(true);
    });
    no
}
fn found(e: Entry) -> Option<Entry> {
    Some(Entry { under: short(e.path.parent()?), found: true, ..e })
}
struct Portions<'a> {
    link: &'a Link,
    no: u64,
    all: usize,
    now: Vec<Entry>,
    since: Instant,
}
impl Portions<'_> {
    fn add(&mut self, e: Entry) {
        self.all += 1;
        self.now.push(e);
        if self.since.elapsed() > Duration::from_millis(180) {
            self.send(false);
        }
    }
    fn send(&mut self, last: bool) {
        self.link.send(Msg::Found(self.no, std::mem::take(&mut self.now), last));
        self.since = Instant::now();
    }
}

/// A folder without what is the same for everything of the user.
pub fn short(p: &Path) -> String {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    match home.as_ref().and_then(|h| p.strip_prefix(h).ok()) {
        Some(r) if !r.as_os_str().is_empty() => r.to_string_lossy().into_owned(),
        _ => p.to_string_lossy().into_owned(),
    }
}

/// Files somebody may want to go to: the last ones used, what is kept on the side, and all below `roots`.
pub fn gather(link: &Link, turn: &Turn, kept: Vec<Item>, roots: Vec<PathBuf>) -> u64 {
    let (link, turn, no) = (link.clone(), turn.clone(), turn.next());
    thread("gather", move || {
        const MOST: usize = 25_000;
        let mut kinds = kinds();
        let last = apps::recent(20).into_iter().map(|r| PathBuf::from(r.1));
        let first = last.chain(kept.into_iter().map(|i| i.path)).filter_map(|p| found(one(None, p, &mut kinds)?)).collect();
        link.send(Msg::Pool(no, first));
        let mut v = vec![];
        let mut n = 0;
        walk(&roots, false, |f, m, _, _| {
            n += 1;
            v.extend(found(entry(f.file_name().to_string_lossy().into_owned(), f.path(), m, &mut kinds)));
            if v.len() == 4000 {
                link.send(Msg::Pool(no, std::mem::take(&mut v)));
            }
            n < MOST && turn.is(no)
        });
        link.send(Msg::Pool(no, v));
    });
    no
}
/// The same from the index of Windows, for what was not gathered.
pub fn ask(link: &Link, no: u64, query: String) {
    let link = link.clone();
    thread("ask", move || {
        let mut kinds: Kinds = kinds();
        let hits = files::search(&query, 30).unwrap_or_default();
        link.send(Msg::Pool(no, hits.into_iter().filter_map(|h| found(one(None, h.path.into(), &mut kinds)?)).collect()));
    });
}

/// Which of the files are meant, the best first. What is below `here`, and the first `used`, are more likely.
pub fn best(pool: &[Entry], query: &str, here: Option<&Path>, used: usize, most: usize) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..pool.len().min(most)).collect();
    }
    let mut v: Vec<(i32, usize, usize)> = pool
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            // Words may be about the folder as well, but the name counts more.
            let s = score(query, &e.name).or_else(|| Some(score(query, &format!("{} {}", e.under, e.name))? - 500))?;
            let near = if here.is_some_and(|h| e.path.starts_with(h)) { 250 } else { 0 };
            let last = if i < used { 150 } else { 0 };
            Some((-s - near.max(last), e.under.len(), i))
        })
        .collect();
    v.sort_unstable();
    v.into_iter().take(most).map(|x| x.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_first_then_folders() {
        let e = |under: &str, name: &str| Entry { name: name.into(), under: under.into(), path: Path::new(under).join(name), ..Default::default() };
        let v = [e("Studio", "Plan.md"), e(r"Studio\Launch", "Notes.md"), e(r"Studio\Old\Older", "Launch plan.md"), e("Studio", "Launch plan.md")];
        assert_eq!(best(&v, "launch", None, 0, 9), [3, 2, 1]);
        assert_eq!(best(&v, "launch notes", None, 0, 9), [1]);
        assert_eq!(best(&v, "", None, 0, 2), [0, 1]);
        // What is close by, or was used, comes before a slightly better name.
        let v = [e("Far", "Plan.md"), e("Here", "My plan.md"), e("Far", "Old plan.md")];
        assert_eq!(best(&v, "plan", None, 0, 9), [0, 2, 1]);
        assert_eq!(best(&v, "plan", Some(Path::new("Here")), 0, 9)[0], 1);
        assert_eq!(best(&v, "old", None, 1, 9), [2]);
    }
    #[test]
    fn finds_below_and_inside() {
        let dir = std::env::temp_dir().join(format!("smooth-explorer-hunt-{}", std::process::id()));
        for d in ["a/deep", "node_modules/x"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("a/deep/Budget.txt"), "x").unwrap();
        std::fs::write(dir.join("a/Trip.md"), "# Rome\nthe Budget is small\n").unwrap();
        std::fs::write(dir.join("node_modules/x/budget.js"), "x").unwrap();
        let mut seen = vec![];
        walk(std::slice::from_ref(&dir), false, |f, _, under, first| {
            seen.push((f.file_name().to_string_lossy().into_owned(), under.to_string_lossy().into_owned(), first));
            true
        });
        assert!(seen.contains(&("Budget.txt".into(), r"a\deep".into(), false)) && seen.contains(&("a".into(), "".into(), true)));
        assert!(!seen.iter().any(|s| s.0 == "budget.js"));
        assert_eq!(says(&dir.join("a/Trip.md"), "budget").as_deref(), Some("the Budget is small"));
        assert_eq!(says(&dir.join("a/Trip.md"), "paris"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

//! What the notes around a note say about each other: which links to which. Read on a thread, never written anywhere.
use crate::md::{self, Link, Open};
use crate::note::{is_note, MOST};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Leaf {
    pub path: PathBuf,
    /// The names it links to, in small letters, and the line each is in.
    pub links: Vec<(String, String)>,
    pub tags: Vec<String>,
}
/// All notes that belong together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vault {
    pub root: PathBuf,
    pub notes: Vec<Leaf>,
}

pub fn name(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
/// The folder Obsidian would open, or the one the note is in.
pub fn root(note: &Path) -> PathBuf {
    let own = note.parent().unwrap_or(note);
    own.ancestors().find(|d| d.join(".obsidian").is_dir()).unwrap_or(own).to_path_buf()
}
pub fn leaf(path: PathBuf, text: &str) -> Leaf {
    let mut l = Leaf { path, ..Default::default() };
    let mut open = Open::default();
    for (i, s) in text.lines().enumerate() {
        let line = md::line(s, &mut open, i == 0);
        if line.links.is_empty() && !s.contains('#') {
            continue;
        }
        let words = md::plain(s, &line);
        for k in &line.links {
            let to = match k {
                Link::Note(n) => n.clone(),
                Link::Web(w) if !w.contains("://") && w.to_lowercase().ends_with(".md") => w.replace("%20", " "),
                Link::Web(_) => continue,
            };
            l.links.push((key(&to), words.clone()));
        }
        let mut tag = String::new();
        for (c, k) in s.chars().zip(&line.looks).chain([(' ', &md::Look::default())]) {
            if k.bits & md::TAG != 0 {
                tag.push(c);
            } else if !tag.is_empty() {
                l.tags.push(std::mem::take(&mut tag));
            }
        }
    }
    l.tags.sort();
    l.tags.dedup();
    l
}
/// Links name a note with or without its folder and ending.
fn key(s: &str) -> String {
    let s = s.replace('\\', "/").to_lowercase();
    let s = s.rsplit('/').next().unwrap_or_default();
    s.strip_suffix(".md").unwrap_or(s).to_string()
}

impl Vault {
    pub fn read(root: PathBuf) -> Vault {
        const FILES: usize = 5000;
        const FOLDERS: usize = 4000;
        let (mut notes, mut todo, mut seen) = (vec![], std::collections::VecDeque::from([root.clone()]), 0);
        while let Some(d) = todo.pop_front().filter(|_| seen < FOLDERS && notes.len() < FILES) {
            seen += 1;
            for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let (p, n) = (f.path(), f.file_name());
                // Links to folders are not followed, so there is no going round in circles.
                let Ok(t) = f.file_type() else { continue };
                if t.is_dir() {
                    if !n.to_string_lossy().starts_with('.') && n != "node_modules" && n != "target" {
                        todo.push_back(p);
                    }
                } else if is_note(&p) && f.metadata().is_ok_and(|m| m.len() <= MOST) {
                    let text = std::fs::read(&p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                    notes.push(leaf(p, &text));
                }
            }
        }
        notes.sort_by_key(|l| name(&l.path).to_lowercase());
        Vault { root, notes }
    }
    /// The note of a name. The nearest one, if there are several.
    pub fn find(&self, to: &str, from: &Path) -> Option<PathBuf> {
        let k = key(to);
        let near = |p: &Path| p.ancestors().zip(1..).find(|(a, _)| from.starts_with(a)).map_or(usize::MAX, |x| x.1);
        self.notes.iter().filter(|l| key(&name(&l.path)) == k).min_by_key(|l| near(&l.path)).map(|l| l.path.clone())
    }
    /// Notes with a link to this one, and what they say there.
    pub fn back(&self, to: &Path) -> Vec<(PathBuf, String)> {
        let k = key(&name(to));
        self.notes.iter().filter(|l| l.path != to).filter_map(|l| Some((l.path.clone(), l.links.iter().find(|x| x.0 == k)?.1.trim().to_string()))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_links_to_whom() {
        let l = |p: &str, t: &str| leaf(PathBuf::from(p), t);
        let v = Vault {
            root: r"C:\v".into(),
            notes: vec![l(r"C:\v\Plan.md", "# Plan #work\nsee [[Video|the film]]"), l(r"C:\v\a\Video.md", "**About** [the plan](../Plan.md) #work #x/y"), l(r"C:\v\b\Video.md", "```\n[[Plan]]\n```")],
        };
        assert_eq!(v.back(Path::new(r"C:\v\Plan.md")), [(r"C:\v\a\Video.md".into(), "About the plan #work #x/y".to_string())]);
        assert_eq!(v.back(Path::new(r"C:\v\a\Video.md"))[0].1, "see the film");
        assert_eq!(v.find("video", Path::new(r"C:\v\b\Other.md")), Some(r"C:\v\b\Video.md".into()));
        assert_eq!(v.find("Nothing", Path::new(r"C:\v\Plan.md")), None);
        assert_eq!(v.notes[1].tags, ["#work", "#x/y"]);
    }
}

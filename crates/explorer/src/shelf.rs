//! What one keeps at hand: things pinned to the side, and workspaces, which gather files and folders from anywhere.
//! Only paths are written down. Nothing in here moves, copies or deletes a file.
use crate::ops::same;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub path: PathBuf,
    /// Known since it was put here, so that a sleeping drive need not be asked.
    pub dir: bool,
}
impl Item {
    pub fn new(path: PathBuf) -> Item {
        Item { dir: path.is_dir(), path }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Space {
    pub name: String,
    pub items: Vec<Item>,
    /// What is in it shows on the side.
    pub open: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    /// `None` until somebody changes them: the usual folders of the user.
    pub pins: Option<Vec<Item>>,
    pub spaces: Vec<Space>,
}

fn has(v: &[Item], p: &Path) -> bool {
    v.iter().any(|i| same(&i.path, p))
}
/// Put things somewhere in a list. What is there already comes along to the new place.
fn put(v: &mut Vec<Item>, new: Vec<Item>, at: usize) {
    let before = v.iter().take(at).filter(|i| has(&new, &i.path)).count();
    v.retain(|i| !has(&new, &i.path));
    let at = (at.min(v.len() + before) - before).min(v.len());
    v.splice(at..at, new);
}

impl Shelf {
    /// `usual` are the folders to start from.
    fn pins(&mut self, usual: &[Item]) -> &mut Vec<Item> {
        self.pins.get_or_insert_with(|| usual.to_vec())
    }
    pub fn pinned(&self, usual: &[Item], p: &Path) -> bool {
        has(self.pins.as_deref().unwrap_or(usual), p)
    }
    pub fn pin(&mut self, usual: &[Item], new: Vec<Item>, at: usize) {
        put(self.pins(usual), new, at);
    }
    pub fn unpin(&mut self, usual: &[Item], p: &Path) {
        self.pins(usual).retain(|i| !same(&i.path, p));
    }

    pub fn space(&self, name: &str) -> Option<&Space> {
        self.spaces.iter().find(|s| s.name.to_lowercase() == name.to_lowercase())
    }
    pub fn space_mut(&mut self, name: &str) -> Option<&mut Space> {
        self.spaces.iter_mut().find(|s| s.name.to_lowercase() == name.to_lowercase())
    }
    /// A new workspace, with a name nobody else has.
    pub fn start(&mut self, items: Vec<Item>) -> String {
        let name = (1..).map(|n| if n == 1 { "Workspace".to_string() } else { format!("Workspace {n}") }).find(|n| self.space(n).is_none()).unwrap_or_default();
        self.spaces.push(Space { name: name.clone(), open: !items.is_empty(), items });
        name
    }
    /// Returns whether it is called that now. Two of the same name could not be told apart.
    pub fn rename(&mut self, old: &str, new: &str) -> bool {
        let taken = self.space(new).is_some() && old.to_lowercase() != new.to_lowercase();
        let good = !new.trim().is_empty() && !taken;
        match self.space_mut(old) {
            Some(s) if good => s.name = new.trim().into(),
            _ => return false,
        }
        true
    }
    pub fn close(&mut self, name: &str) {
        self.spaces.retain(|s| s.name != name);
    }
    /// Returns how many were not in it before.
    pub fn add(&mut self, name: &str, items: Vec<Item>) -> usize {
        let Some(s) = self.space_mut(name) else { return 0 };
        let new: Vec<Item> = items.into_iter().filter(|i| !has(&s.items, &i.path)).collect();
        let n = new.len();
        s.items.extend(new);
        n
    }
    pub fn take(&mut self, name: &str, paths: &[PathBuf]) {
        if let Some(s) = self.space_mut(name) {
            s.items.retain(|i| !paths.iter().any(|p| same(p, &i.path)));
        }
    }
    /// Files were moved or renamed: what points to them goes along. Returns whether anything did.
    pub fn follow(&mut self, moves: &[(PathBuf, PathBuf)]) -> bool {
        let mut any = false;
        let all = self.pins.iter_mut().flatten().chain(self.spaces.iter_mut().flat_map(|s| &mut s.items));
        for i in all {
            for (was, now) in moves {
                // The thing itself, or a folder around it.
                let Some(up) = i.path.ancestors().position(|a| same(a, was)) else { continue };
                let rest: Vec<_> = i.path.components().rev().take(up).collect();
                i.path = rest.into_iter().rev().fold(now.clone(), |p, c| p.join(c));
                any = true;
                break;
            }
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn items(v: &[&str]) -> Vec<Item> {
        v.iter().map(|p| Item { path: format!("C:\\{p}").into(), dir: true }).collect()
    }
    fn names(v: &[Item]) -> Vec<String> {
        v.iter().map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }
    #[test]
    fn pins_start_from_the_usual_folders() {
        let usual = items(&["a", "b", "c"]);
        let mut s = Shelf::default();
        assert!(s.pinned(&usual, Path::new("c:\\B")) && s.pins.is_none());
        s.unpin(&usual, Path::new("c:\\B"));
        assert_eq!(names(s.pins.as_ref().unwrap()), ["a", "c"]);
        s.pin(&usual, items(&["x"]), 1);
        assert_eq!(names(s.pins.as_ref().unwrap()), ["a", "x", "c"]);
        // Down past the others, and up again.
        s.pin(&usual, items(&["a"]), 3);
        assert_eq!(names(s.pins.as_ref().unwrap()), ["x", "c", "a"]);
        s.pin(&usual, items(&["a"]), 0);
        assert_eq!(names(s.pins.as_ref().unwrap()), ["a", "x", "c"]);
        s.pin(&usual, items(&["x"]), 99);
        assert_eq!(names(s.pins.as_ref().unwrap()), ["a", "c", "x"]);
    }
    #[test]
    fn workspaces_hold_things_once() {
        let mut s = Shelf::default();
        assert_eq!((s.start(items(&["a"])), s.start(vec![])), ("Workspace".into(), "Workspace 2".into()));
        assert_eq!((s.add("workspace", items(&["A", "b"])), s.add("nobody", items(&["b"]))), (1, 0));
        assert_eq!(names(&s.space("Workspace").unwrap().items), ["a", "b"]);
        assert!(!s.rename("Workspace", "WORKSPACE 2") && !s.rename("Workspace", " ") && s.rename("Workspace", " Trailer "));
        assert!(s.rename("Trailer", "trailer"));
        s.take("trailer", &["c:\\A".into()]);
        assert_eq!(names(&s.space("Trailer").unwrap().items), ["b"]);
        s.close("trailer");
        assert_eq!(s.spaces.len(), 1);
    }
    #[test]
    fn follows_what_moves() {
        let mut s = Shelf { pins: Some(items(&["work", "work\\film", "works"])), ..Default::default() };
        s.start(items(&["work\\film\\cut.md"]));
        assert!(s.follow(&[("c:\\Work".into(), "D:\\old".into())]));
        let v: Vec<String> = s.pins.iter().flatten().chain(&s.spaces[0].items).map(|i| i.path.to_string_lossy().into_owned()).collect();
        assert_eq!(v, ["D:\\old", "D:\\old\\film", "C:\\works", "D:\\old\\film\\cut.md"]);
        assert!(!s.follow(&[("C:\\other".into(), "C:\\x".into())]));
    }
}

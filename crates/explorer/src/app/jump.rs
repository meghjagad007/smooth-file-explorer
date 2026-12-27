//! Finding things: in the folders below the one in front, and from everywhere by a few letters.
use super::*;
use crate::hunt::{self, Where};

impl App {
    // ---- below this folder ----

    /// Letters come one after the other; the search waits for a short rest between them.
    pub(super) fn hunt_soon(&mut self) {
        const REST: Duration = Duration::from_millis(180);
        self.turn.next();
        let t = self.tab_mut();
        let some = !t.query.trim().is_empty() && self.st.hunted();
        self.tab_mut().hunt = some.then_some(0);
        self.hunt_at = some.then(|| Instant::now() + REST);
        if some {
            self.after(REST.as_millis() as u32 + 1);
        }
        self.dirty.insert(Isle::Files);
    }
    pub(super) fn hunt(&mut self) {
        self.hunt_at = None;
        let t = self.st.tab();
        let at = match &t.place {
            Place::Folder(p) => Where::Below(vec![p.clone()], true),
            Place::Space(n) => Where::Below(self.st.shelf.space(n).map(|s| s.items.iter().filter(|i| i.dir).map(|i| i.path.clone()).collect()).unwrap_or_default(), false),
            Place::Home | Place::Computer => Where::Everywhere,
            _ => return,
        };
        let no = hunt::search(&self.link, &self.turn, at, t.query.clone(), self.st.kept.hidden);
        self.tab_mut().hunt = Some(no);
        self.hunt_first = true;
    }
    pub(super) fn found(&mut self, no: u64, v: Vec<Entry>, last: bool) {
        let k = &self.st.kept;
        let (sort, down, hidden) = (k.sort, k.down, k.hidden);
        let Some(i) = self.st.tabs.iter().position(|t| t.hunt == Some(no)) else { return };
        let t = &mut self.st.tabs[i];
        if last {
            t.hunt = None;
        }
        let first = std::mem::take(&mut self.hunt_first);
        t.more(v, first, sort, down, hidden);
        if i == self.st.now {
            self.relay = true;
            self.want_peek();
            self.dirty.extend([Isle::Files, Isle::Details, Isle::Pill]);
        }
    }

    // ---- from everywhere ----

    pub(super) fn open_jump(&mut self) {
        if self.st.jump.is_some() {
            return self.stop_typing();
        }
        self.close_menu();
        self.leave_typing();
        let mut kept = self.st.pins().to_vec();
        kept.extend(self.st.shelf.spaces.iter().flat_map(|s| s.items.iter().cloned()));
        let mut roots: Vec<PathBuf> = match &self.st.tab().place {
            // All of a disk is more than anybody wants to choose from.
            Place::Folder(p) if p.parent().is_some() => vec![p.clone()],
            Place::Note(p) => vec![vault::root(p)],
            _ => vec![],
        };
        roots.extend(kept.iter().filter(|i| i.dir).map(|i| i.path.clone()));
        let here = if matches!(self.st.tab().place, Place::Folder(_) | Place::Note(_)) { roots.first().cloned() } else { None };
        let no = hunt::gather(&self.link, &self.jump_turn, kept, roots);
        self.st.jump = Some(Jump { no, query: String::new(), pool: vec![], seen: HashSet::new(), hits: vec![], at: 0, ready: false, here, used: 0 });
        self.st.edit = Some((Field::Jump, TextBox::new("")));
        self.place_caret();
        self.lay_jump();
    }
    pub(super) fn shut_jump(&mut self) {
        if self.st.jump.take().is_some() {
            self.jump_turn.next();
            self.ask_at = None;
            self.lay_jump();
        }
    }
    pub(super) fn lay_jump(&mut self) {
        let (ww, wh) = (self.size.0 as f32 / self.k, self.size.1 as f32 / self.k);
        let r = self.st.jump.as_ref().map(|j| {
            let (w, h) = (620.0_f32.min(ww - 40.0), j.high());
            rect((ww - w) / 2.0, (wh * 0.16).min(wh - h - 20.0).max(MARGIN), w, h)
        });
        let on = quick(self.st.motion.follow());
        self.settle(Isle::Jump, r, on);
        self.dirty.insert(Isle::Jump);
    }
    /// Other letters, or more files to choose from.
    pub(super) fn seek(&mut self, typed: bool) {
        const REST: Duration = Duration::from_millis(160);
        let Some((Field::Jump, t)) = &self.st.edit else { return };
        let q = t.text.clone();
        let Some(j) = &mut self.st.jump else { return };
        let was = j.hits.get(j.at).map(|i| j.pool[*i].path.clone());
        j.hits = hunt::best(&j.pool, &q, j.here.as_deref(), j.used, JUMP_ROWS);
        // What was chosen stays, unless something else is looked for.
        j.at = was.filter(|_| !typed).and_then(|p| j.hits.iter().position(|i| j.pool[*i].path == p)).unwrap_or(0);
        if typed {
            let some = q.trim().chars().count() >= 2;
            self.ask_at = some.then(|| Instant::now() + REST);
            if some {
                self.after(REST.as_millis() as u32 + 1);
            }
        }
        self.lay_jump();
    }
    pub(super) fn ask(&mut self) {
        self.ask_at = None;
        if let (Some(j), Some((Field::Jump, t))) = (&self.st.jump, &self.st.edit) {
            hunt::ask(&self.link, j.no, t.text.clone());
        }
    }
    pub(super) fn pool(&mut self, no: u64, v: Vec<Entry>) {
        let Some(j) = self.st.jump.as_mut().filter(|j| j.no == no) else { return };
        for e in v {
            if j.seen.insert(e.path.clone()) {
                j.pool.push(e);
            }
        }
        if !std::mem::replace(&mut j.ready, true) {
            j.used = j.pool.len();
        }
        self.seek(false);
    }
    pub(super) fn step_jump(&mut self, by: isize) {
        if let Some(j) = self.st.jump.as_mut().filter(|j| !j.hits.is_empty()) {
            j.at = (j.at as isize + by).rem_euclid(j.hits.len() as isize) as usize;
            self.dirty.insert(Isle::Jump);
        }
    }
    /// Go to one of them, or only to where it is.
    pub(super) fn jump_to(&mut self, i: usize, show: bool) {
        let Some(e) = self.st.jump.as_ref().and_then(|j| Some(j.pool[*j.hits.get(i)?].clone())) else { return };
        self.stop_typing();
        if show {
            self.act(Act::Show(e.path));
        } else if e.dir {
            self.go(Place::Folder(e.path));
        } else if is_note(&e.path) {
            self.go(Place::Note(e.path));
        } else {
            self.cmds.push(Cmd::Open(e.path.to_string_lossy().into_owned()));
        }
    }
}

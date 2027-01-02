//! Writing a note in the details, with the files still there next to it.
use super::*;

/// No surface is higher than this, in pixels. Longer notes are written in a tab.
const HIGHEST: f32 = 15_000.0;

impl App {
    /// Take the note that is read in the details into the hand, with the caret at a place.
    pub(super) fn begin_beside(&mut self, at: Option<Pos>) {
        let Some(path) = self.st.peek.as_ref().filter(|k| is_note(&k.path)).map(|k| k.path.clone()) else { return };
        self.leave_typing();
        if let Err(e) = self.take_in(&path) {
            return self.say(e, false);
        }
        if let Some(p) = self.st.pages.get_mut(&path) {
            p.read = false;
            let at = at.unwrap_or(p.note.caret);
            p.note.place(at, false);
        }
        self.st.beside = Some(path);
        self.lay_beside();
        if self.too_long() {
            return self.beside_to_tab();
        }
        self.place_caret();
        self.see_caret();
    }
    /// It is on the disk when the hand leaves it, and read again like any other.
    pub(super) fn leave_beside(&mut self) {
        let Some(path) = self.st.beside.take() else { return };
        self.save_all();
        if let (Some(p), Some(k)) = (self.st.pages.get(&path), self.st.peek.as_mut().filter(|k| k.path == path)) {
            // Until the file was read again.
            k.body = Some(Ok(Body::Note(Page::beside(p.note.clone()))));
            k.cut = false;
        }
        let shown = self.st.tabs.iter().any(|t| t.place.note() == Some(&path));
        if !shown && self.st.pages.get(&path).is_some_and(|p| !p.note.changed()) {
            self.st.pages.remove(&path);
        }
        self.place_caret();
        self.want_peek();
        self.dirty.insert(Isle::Details);
    }
    /// The same note where it has more room, with the caret where it was.
    pub(super) fn beside_to_tab(&mut self) {
        let Some(path) = self.st.beside.take() else { return };
        self.place_caret();
        self.go(Place::Note(path));
        self.lay_page();
        self.see_caret();
    }
    pub(super) fn lay_beside(&mut self) {
        let Some(path) = self.st.beside.clone() else { return };
        let (w, sh) = (self.panel(Isle::Details).at.w, self.gfx.shared.clone());
        let Some(p) = self.st.pages.get_mut(&path) else { return };
        p.narrow(true);
        p.lay(&sh, w, &path);
        // Scrolling goes as far as that.
        self.panel_mut(Isle::Details).high = beside_high(&self.st);
    }
    pub(super) fn too_long(&self) -> bool {
        self.st.beside.is_some() && self.panel(Isle::Details).high * self.k > HIGHEST
    }
    pub(super) fn see_beside(&mut self) {
        let Some(p) = self.st.paper() else { return };
        let (_, y, h) = p.spot(p.note.caret);
        let (y, d) = (y + PEEK, self.panel(Isle::Details));
        let (at, high) = (d.scroll.target(), d.at.h);
        let to = if y < at + 24.0 {
            y - 24.0
        } else if y + h > at + high - 40.0 {
            y + h - high + 40.0
        } else {
            return;
        };
        self.pan(Isle::Details, to, quick(self.st.motion.follow()));
    }
    /// Another program wrote to it, and there is nothing new of ours.
    pub(super) fn renew_beside(&mut self) {
        let Some(path) = self.st.beside.clone() else { return };
        let now = stamp(&path);
        let Some(p) = self.st.pages.get_mut(&path) else { return };
        if !p.note.changed() && now.is_some() && now != p.note.stamp && p.note.renew(&path).is_ok() {
            p.words = p.note.words();
            self.lay_beside();
            self.place_caret();
            self.dirty.insert(Isle::Details);
        }
    }
    pub(super) fn press_beside(&mut self, x: f32, y: f32, m: Mods, twice: bool) {
        let high = self.st.paper().map_or(0.0, |p| p.high);
        let on = match self.on_peek(x, y) {
            Some(on) => on,
            // Below the last line.
            None if self.panel(Isle::Details).inside(x, y).1 >= PEEK + high => match self.st.paper() {
                Some(p) => On::Text(p.note.last()),
                None => return,
            },
            None => return,
        };
        self.press_paper(on, m, twice);
    }
    /// The pointer went on with the button down: everything between is selected.
    pub(super) fn select_beside(&mut self, x: f32, y: f32) {
        let d = self.panel(Isle::Details).at;
        let past = (y - d.bottom()).max(0.0) + (y - d.y).min(0.0);
        if past != 0.0 {
            self.pan(Isle::Details, self.panel(Isle::Details).scroll.target() + past.clamp(-40.0, 40.0), None);
        }
        let (px, py) = self.panel(Isle::Details).inside(x, y.clamp(d.y, d.bottom()));
        let Some(p) = self.st.paper() else { return };
        if let On::Text(at) | On::Link(_, at) = p.on(px - p.x, (py - PEEK).clamp(0.0, (p.high - 1.0).max(0.0))) {
            self.write(|page| page.note.place(at, true));
        }
    }
    /// What an action means while a note is written in the details. Returns whether that was all.
    pub(super) fn act_beside(&mut self, a: &Act) -> bool {
        match a {
            Act::Open => self.beside_to_tab(),
            Act::Beside => self.leave_beside(),
            Act::Around(_) | Act::NoteLink | Act::Task | Act::SelectAll | Act::Copy | Act::Cut | Act::Paste | Act::Undo => return self.act_page(a),
            // It says something for a moment, or shows something, and the hand stays.
            Act::Settings | Act::Minimise | Act::Maximise => return false,
            _ => {
                self.leave_beside();
                return false;
            }
        }
        true
    }
}
/// How high the details are with a note in the hand.
fn beside_high(st: &State) -> f32 {
    st.paper().map_or(0.0, |p| PEEK + p.high + BELOW)
}

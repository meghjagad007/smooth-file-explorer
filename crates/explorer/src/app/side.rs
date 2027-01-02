//! The islands at the sides: how wide they are, what is pinned, workspaces, and a note read next to the files.
use super::*;

impl App {
    // ---- how wide ----

    pub(super) fn width(&mut self, i: Isle) -> &mut f32 {
        let k = &mut self.st.kept;
        if i == Isle::Side {
            &mut k.side_width
        } else {
            &mut k.details_width
        }
    }
    /// The gap that makes an island wider.
    pub(super) fn grip_at(&self, x: f32, y: f32) -> Option<Isle> {
        let f = self.panel(Isle::Files).at;
        if y < f.y || y > f.bottom() {
            return None;
        }
        let near = |from: f32, to: f32| x >= from - 1.0 && x < to + 1.0;
        let shown = |i| self.panel(i).glass.visible();
        if shown(Isle::Side) && near(self.panel(Isle::Side).at.right(), f.x) {
            Some(Isle::Side)
        } else if shown(Isle::Details) && near(f.right(), self.panel(Isle::Details).at.x) {
            Some(Isle::Details)
        } else {
            None
        }
    }
    pub(super) fn show_grip(&self, i: Option<Isle>, held: bool) {
        let (on, time) = (self.st.motion.follow(), self.st.motion.content_in());
        let Some(i) = i else {
            let _ = self.grip.hide(time);
            return;
        };
        let f = self.panel(Isle::Files).at;
        let x = if i == Isle::Side { f.x - GAP / 2.0 } else { f.right() + GAP / 2.0 };
        let long = if held { 84.0 } else { 44.0 };
        let _ = self.grip.color(&self.gfx, if held { self.st.pal.accent } else { self.st.pal.dim });
        let r = rect(x - 2.0, f.cy() - long / 2.0, 4.0, long);
        // It keeps up with the hand, and grows on its own.
        let same = self.grip.at().is_some_and(|a| (a.x - r.x * self.k).abs() < 0.5);
        let _ = self.grip.go(r.scale(self.k), 2.0 * self.k, on.filter(|_| same), time);
    }
    /// The edge of an island goes to `x`.
    pub(super) fn widen(&mut self, i: Isle, x: f32) {
        let at = self.panel(i).at;
        let w = if i == Isle::Side { x - at.x } else { at.right() - x };
        // As far as there is room, so that the hand never runs ahead.
        let all = self.size.0 as f32 / self.k - 2.0 * MARGIN - FILES - GAP;
        let other = |o: Isle| if self.panel(o).glass.visible() { self.panel(o).at.w + GAP } else { 0.0 };
        let w = if i == Isle::Side { w.min(all - other(Isle::Details)).clamp(SIDE.0, SIDE.1) } else { w.min(all - other(Isle::Side)).max(PANE) };
        if *self.width(i) != w {
            *self.width(i) = w;
            self.relay = true;
            // The gap goes along.
            self.lay();
            self.show_grip(Some(i), true);
        }
    }

    // ---- what is higher than its island ----

    /// Move what is in an island up and down.
    pub(super) fn pan(&mut self, i: Isle, y: f32, on: Option<Spring>) {
        let k = self.k;
        let p = self.panel_mut(i);
        let y = (y.clamp(0.0, p.room()) * k).round() / k;
        if y == p.scroll.target() {
            return;
        }
        p.scroll.go(Instant::now(), y, on);
        let _ = go(&p.scroller, h!("Offset.Y"), None, -y * k, on, Duration::ZERO);
        self.place_side_bar(i, on);
        self.after(220);
    }
    fn place_side_bar(&self, i: Isle, on: Option<Spring>) {
        let p = self.panel(i);
        if p.room() <= 1.0 {
            let _ = p.bar.hide(Duration::ZERO);
            return;
        }
        // The corners of the island are round.
        let b = bar_rect(p.at.w, p.at.h - 28.0, p.room(), p.scroll.target()).offset(2.0, 14.0).scale(self.k);
        let _ = p.bar.go(b, b.w / 2.0, on, self.st.motion.content_in());
    }
    /// After painting: where it is scrolled to may be past the end, and long content fades at the edges.
    pub(super) fn fit(&mut self, i: Isle) -> Result<()> {
        let (gfx, k) = (self.gfx.clone(), self.k);
        let to = self.panel(i).scroll.target();
        self.pan(i, to, None);
        let p = self.panel_mut(i);
        let want = (p.room() > 1.0).then_some((p.at.h * k, p.high * k));
        if p.soft != want {
            match want {
                Some((view, total)) => soft_edges(&gfx, &p.layer, &p.scroller.cast()?, 0.0, view.round(), total.round(), 18.0 * k)?,
                None => p.layer.visual.SetBrush(p.layer.brush())?,
            }
            p.soft = want;
        }
        self.place_side_bar(i, None);
        Ok(())
    }
    pub(super) fn fade_details(&self) {
        let p = self.panel(Isle::Details);
        let _ = fade(&p.scroller, Some(0.25), 1.0, self.st.motion.content_in(), Duration::ZERO);
    }

    // ---- what a button does ----

    pub(super) fn show_tip(&mut self, i: Isle, n: usize) {
        let Some(s) = self.panel(i).spots.get(n).cloned() else { return };
        let Some(text) = tip(&self.st, &s.act) else { return };
        let p = self.panel(i);
        let (ww, wh) = (self.size.0 as f32 / self.k, self.size.1 as f32 / self.k);
        let w = (self.gfx.shared.measure(&text, 12.5, 400, None).0 + 26.0).min(ww - 2.0 * MARGIN);
        let r = s.r.offset(p.at.x, p.at.y - p.scroll.target());
        let (x, y) = if i == Isle::Side { (p.at.right() + 6.0, r.cy() - TIP_HEIGHT / 2.0) } else { (r.cx() - w / 2.0, r.bottom() + 9.0) };
        let y = if y + TIP_HEIGHT > wh - 6.0 || i == Isle::Pill { r.y - TIP_HEIGHT - 9.0 } else { y };
        self.st.tip = Some(text);
        self.settle(Isle::Tip, Some(rect(x.clamp(MARGIN, ww - MARGIN - w), y, w, TIP_HEIGHT)), None);
        self.dirty.insert(Isle::Tip);
    }
    pub(super) fn hide_tip(&mut self) {
        self.tip = None;
        if self.st.tip.take().is_some() {
            self.settle(Isle::Tip, None, None);
        }
    }

    // ---- pins and tabs in the hand ----

    pub(super) fn row_at(&self, x: f32, y: f32) -> Option<(Rect, Row)> {
        let (x, y) = self.panel(Isle::Side).inside(x, y);
        self.rows.iter().rev().find(|r| r.0.contains(x, y)).copied()
    }
    /// The mouse went on with the button down. Returns whether it takes something along.
    pub(super) fn pick_up(&mut self, i: Isle, n: usize) -> bool {
        let (px, py) = self.pressed;
        let Some(s) = self.panel(i).spots.get(n).cloned() else { return false };
        let _ = self.panel(i).hover.squeeze(0.0, self.st.motion.feedback());
        self.hide_tip();
        match (i, &s.act) {
            (Isle::Tabs, Act::Tab(t)) => {
                let t = *t;
                self.act(Act::Tab(t));
                let grab = px - self.panel(i).at.x - s.r.x;
                self.st.lift = Some(Lift { isle: i, n: t, at: s.r.x });
                self.down = Some(Down::Row(i, grab));
            }
            (Isle::Side, _) => match self.row_at(px, py) {
                Some((r, Row::Pin(n))) => {
                    let usual = self.st.usual.clone();
                    self.st.shelf.pins.get_or_insert(usual);
                    let y = self.panel(i).inside(px, py).1;
                    self.st.lift = Some(Lift { isle: i, n, at: r.y });
                    self.down = Some(Down::Row(i, y - r.y));
                }
                Some((_, Row::Kept(n, m))) => {
                    let Some(t) = self.st.shelf.spaces.get(n).and_then(|s| s.items.get(m)).cloned() else { return false };
                    self.take_along(t.path);
                }
                _ => return false,
            },
            _ => return false,
        }
        let _ = self.panel(i).hover.hide(Duration::ZERO);
        self.dirty.insert(i);
        true
    }
    /// From the side into a folder, a workspace, or another program.
    fn take_along(&mut self, p: PathBuf) {
        let loose = self.st.loose_path(&p);
        self.cmds.push(Cmd::Capture(false));
        self.cmds.push(Cmd::Drag(vec![p.to_string_lossy().into_owned()], loose));
    }
    pub(super) fn carry(&mut self, i: Isle, grab: f32, x: f32, y: f32) {
        let Some(l) = self.st.lift else { return };
        let (cx, cy) = self.panel(i).inside(x, y);
        let (at, first, each, count) = if i == Isle::Tabs {
            let wide = self.panel(i).spots.first().map_or(TAB, |s| s.r.w + 4.0);
            (cx - grab, 7.0, wide, self.st.tabs.len())
        } else {
            let w = self.panel(i).at.w;
            if cx > w + 16.0 {
                // Out of the island: now it is a file like any other.
                if let Some(p) = self.st.pins().get(l.n).map(|t| t.path.clone()) {
                    self.put_down();
                    self.take_along(p);
                }
                return;
            }
            (cy - grab, self.rows.iter().find(|r| r.1 == Row::Pins).map_or(0.0, |r| r.0.bottom()), PIN_ROW, self.st.pins().len())
        };
        let at = at.clamp(first, first + (count - 1) as f32 * each);
        let to = ((at - first) / each).round() as usize;
        let mut n = l.n;
        while n != to {
            let next = if to > n { n + 1 } else { n - 1 };
            if i == Isle::Tabs {
                self.st.tabs.swap(n, next);
                self.st.now = next;
            } else if let Some(p) = &mut self.st.shelf.pins {
                p.swap(n, next);
            }
            // The other one makes room.
            self.st.slides.retain(|s| s.isle != i || s.n != n);
            for s in self.st.slides.iter_mut().filter(|s| s.isle == i && s.n == next) {
                s.n = n;
            }
            self.slide(i, n, if to > n { each } else { -each });
            n = next;
        }
        self.st.lift = Some(Lift { isle: i, n, at });
        self.down = Some(Down::Row(i, grab));
        self.dirty.insert(i);
    }
    fn slide(&mut self, isle: Isle, n: usize, by: f32) {
        if !self.st.motion.reduced {
            self.st.slides.push(Slide { isle, n, by, since: Instant::now() });
            self.after(8);
        }
    }
    pub(super) fn put_down(&mut self) {
        let Some(l) = self.st.lift.take() else { return };
        self.dirty.insert(l.isle);
        if l.isle == Isle::Tabs {
            let wide = self.panel(l.isle).spots.first().map_or(TAB, |s| s.r.w + 4.0);
            return self.slide(l.isle, l.n, l.at - 7.0 - l.n as f32 * wide);
        }
        let first = self.rows.iter().find(|r| r.1 == Row::Pins).map_or(0.0, |r| r.0.bottom());
        self.slide(l.isle, l.n, l.at - first - l.n as f32 * PIN_ROW);
        let pins = self.st.shelf.pins.clone();
        self.change_shelf(|s, _| s.pins = pins);
    }

    // ---- pins and workspaces ----

    /// Every change starts from what is on the disk, where another window may have written.
    pub(super) fn change_shelf(&mut self, f: impl FnOnce(&mut Shelf, &[Thing])) {
        let file = shelf_file();
        let mut s: Shelf = store::load(&file);
        f(&mut s, &self.st.usual);
        self.st.shelf = s;
        if let Err(e) = store::save(&file, &self.st.shelf) {
            self.say(format!("This cannot be remembered. {e}"), false);
        }
        self.shelf_changed();
    }
    pub(super) fn shelf_changed(&mut self) {
        self.dirty.extend([Isle::Side, Isle::Files]);
        if self.st.tab().place.space().is_some() {
            self.load();
        }
    }
    /// The same, and it can be taken back.
    fn change(&mut self, text: String, f: impl FnOnce(&mut Shelf, &[Thing])) {
        let was = self.st.shelf.clone();
        self.change_shelf(f);
        self.undo.push(Step::Shelf(was));
        self.say(text, true);
    }
    pub(super) fn keep_things(&mut self, files: Vec<PathBuf>, to: Aim) {
        let what = if let [one] = &files[..] { self.st.called(one) } else { count(files.len(), "item", "items") };
        let things: Vec<Thing> = files.into_iter().map(Thing::new).collect();
        match to {
            Aim::Pin(n) => self.change(format!("Pinned {what}"), |s, usual| s.pin(usual, things, n)),
            Aim::Space(name) => self.change(format!("Added {what} to {name}"), |s, _| {
                s.add(&name, things);
                if let Some(s) = s.space_mut(&name) {
                    s.open = true;
                }
            }),
            Aim::NewSpace => self.new_space(things),
            Aim::Folder(_) => {}
        }
    }
    fn new_space(&mut self, things: Vec<Thing>) {
        let mut name = String::new();
        let was = self.st.shelf.clone();
        self.change_shelf(|s, _| name = s.start(things));
        self.undo.push(Step::Shelf(was));
        self.ask_space(name);
    }
    /// Let somebody type another name for a workspace.
    fn ask_space(&mut self, name: String) {
        self.stop_typing();
        // The new row has to be there first.
        if self.panel(Isle::Side).glass.visible() {
            let _ = self.paint(Isle::Side);
            let n = self.st.shelf.spaces.iter().position(|s| s.name == name);
            let row = n.and_then(|n| self.rows.iter().find(|r| r.1 == Row::Space(n))).map(|r| r.0);
            let p = self.panel(Isle::Side);
            if let Some(r) = row.filter(|r| r.y < p.scroll.target() || r.bottom() + 10.0 > p.scroll.target() + p.at.h) {
                self.pan(Isle::Side, r.cy() - p.at.h / 2.0, None);
            }
        }
        let mut t = TextBox::new(&name);
        t.select_all();
        self.naming_space = Some(name);
        self.st.edit = Some((Field::Name, t));
        self.lay_name();
        self.dirty.insert(Isle::Name);
        self.place_caret();
    }
    pub(super) fn is_naming(&self) -> bool {
        self.naming.is_some() || self.naming_space.is_some()
    }
    pub(super) fn name_space(&mut self, old: &str, new: &str) {
        if new.is_empty() || new == old {
            return;
        }
        let mut good = false;
        self.change_shelf(|s, _| good = s.rename(old, new));
        if !good {
            return self.say(format!("There is a workspace called \"{new}\" already"), false);
        }
        for t in &mut self.st.tabs {
            for p in std::iter::once(&mut t.place).chain(&mut t.back).chain(&mut t.forward) {
                if p.space() == Some(old) {
                    *p = Place::Space(new.into());
                }
            }
        }
        self.dirty.extend([Isle::Tabs, Isle::Address, Isle::Search, Isle::Files, Isle::Details]);
        self.load();
    }
    /// What is selected, or else what is in front.
    fn chosen_things(&self) -> Vec<PathBuf> {
        let t = self.st.tab();
        let sel = t.selected();
        if sel.is_empty() {
            return t.place.folder().or(t.place.note()).map(PathBuf::from).into_iter().collect();
        }
        sel.iter().map(|e| e.path.clone()).collect()
    }
    /// Go where something is, and select it.
    fn show_in(&mut self, place: Place, p: PathBuf) {
        self.go(place);
        self.tab_mut().sel.clear();
        self.tab_mut().wanted.insert(p);
        self.show = true;
    }
    pub(super) fn open(&mut self, p: PathBuf) {
        if is_note(&p) {
            self.go(Place::Note(p));
        } else {
            self.cmds.push(Cmd::Open(p.to_string_lossy().into_owned()));
        }
    }

    pub(super) fn act_side(&mut self, a: Act) {
        match a {
            Act::Pin(p) => {
                let n = self.st.pins().len();
                self.keep_things(vec![p], Aim::Pin(n));
            }
            Act::Unpin(p) => self.change(format!("Unpinned {}", self.st.called(&p)), |s, usual| s.unpin(usual, &p)),
            Act::UsualPins => self.change("The usual folders are pinned again".into(), |s, usual| {
                let new = usual.iter().filter(|u| !s.pinned(usual, &u.path)).cloned().collect();
                s.pin(usual, new, 0);
            }),
            Act::Fold(n) => self.change_shelf(|s, _| {
                if let Some(s) = s.space_mut(&n) {
                    s.open = !s.open;
                }
            }),
            Act::NewSpace => self.new_space(vec![]),
            Act::NameSpace(n) => self.ask_space(n),
            Act::CloseSpace(n) => {
                self.change(format!("Removed the workspace {n}. Its files are where they were"), |s, _| s.close(&n));
                if self.st.tab().place.space() == Some(&n) {
                    self.go(Place::Home);
                }
            }
            Act::SpaceMenu => {
                let mut v: Vec<Item> = self.st.shelf.spaces.iter().map(|s| item(g::SPACE, &s.name, "", Act::AddTo(Some(s.name.clone())))).collect();
                if !v.is_empty() {
                    v.push(line());
                }
                v.push(item(g::ADD, "New workspace", "", Act::AddTo(None)));
                let (x, y) = self.menu_at;
                self.open_menu(v, x, y);
            }
            Act::AddTo(n) => {
                let files = self.chosen_things();
                self.keep_things(files, n.map_or(Aim::NewSpace, Aim::Space));
            }
            Act::TakeOut => {
                let Some(n) = self.st.tab().place.space().map(String::from) else { return };
                let files: Vec<PathBuf> = self.st.tab().selected().iter().map(|e| e.path.clone()).collect();
                if !files.is_empty() {
                    self.tab_mut().sel.clear();
                    self.chosen();
                    self.change(format!("Took {} out. The files stay", count(files.len(), "item", "items")), |s, _| s.take(&n, &files));
                }
            }
            Act::TakeFrom(n, p) => self.change("Took 1 item out. The file stays".into(), |s, _| s.take(&n, &[p])),
            Act::Show(p) => {
                if let Some(d) = p.parent().map(PathBuf::from) {
                    self.show_in(Place::Folder(d), p);
                }
            }
            Act::Kept(n, p) => self.show_in(Place::Space(n), p),
            Act::InTab(p) => self.open_tab(p, false),
            Act::CloseOthers(i) => {
                if i < self.st.tabs.len() {
                    self.remember_scroll();
                    let moved = i != self.st.now;
                    let all = std::mem::take(&mut self.st.tabs);
                    for (n, t) in all.into_iter().enumerate() {
                        if n == i {
                            self.st.tabs.push(t);
                        } else {
                            self.closed.push(t.place);
                        }
                    }
                    self.st.now = 0;
                    self.relay = true;
                    self.dirty.insert(Isle::Tabs);
                    if moved {
                        self.arrived();
                    }
                }
            }
            Act::Reopen => {
                if let Some(p) = self.closed.pop() {
                    self.open_tab(p, true);
                }
            }
            Act::PropertiesOf(p) => self.cmds.push(Cmd::Properties(p.to_string_lossy().into_owned())),
            Act::Side => {
                self.st.kept.side = !self.st.kept.side;
                self.stop_typing();
                self.relay = true;
            }
            _ => {}
        }
    }

    // ---- menus ----

    pub(super) fn pin_item(&self, p: &std::path::Path) -> Item {
        if self.st.shelf.pinned(&self.st.usual, p) {
            item(g::UNPIN, "Unpin", "", Act::Unpin(p.into()))
        } else {
            item(g::PIN, "Pin to the side", "", Act::Pin(p.into()))
        }
    }
    pub(super) fn side_menu(&mut self, x: f32, y: f32) {
        let own = |t: &Thing| if t.dir { Place::Folder(t.path.clone()) } else { Place::Note(t.path.clone()) };
        let mut v = vec![];
        let tab = |t: &Thing| (t.dir || is_note(&t.path)).then(|| item(g::TAB, "Open in new tab", "", Act::InTab(own(t))));
        match self.row_at(x, y).map(|r| r.1) {
            Some(Row::Pin(n)) => {
                let Some(t) = self.st.pins().get(n).cloned() else { return };
                v.extend(tab(&t));
                v.push(item(g::REVEAL, "Show in its folder", "", Act::Show(t.path.clone())));
                v.push(line());
                v.push(item(g::UNPIN, "Unpin", "", Act::Unpin(t.path.clone())));
                v.push(item(g::INFO, "Properties", "", Act::PropertiesOf(t.path)));
            }
            Some(Row::Space(n)) => {
                let Some(s) = self.st.shelf.spaces.get(n) else { return };
                let n = s.name.clone();
                v.push(item(g::TAB, "Open in new tab", "", Act::InTab(Place::Space(n.clone()))));
                v.push(item(g::RENAME, "Rename", "", Act::NameSpace(n.clone())));
                v.push(line());
                v.push(item(g::LESS, "Remove workspace, keep files", "", Act::CloseSpace(n)));
            }
            Some(Row::Kept(n, m)) => {
                let Some((s, t)) = self.st.shelf.spaces.get(n).and_then(|s| Some((s.name.clone(), s.items.get(m)?.clone()))) else { return };
                v.extend(tab(&t));
                v.push(item(g::REVEAL, "Show in its folder", "", Act::Show(t.path.clone())));
                v.push(self.pin_item(&t.path));
                v.push(line());
                v.push(item(g::LESS, "Take out of this workspace", "", Act::TakeFrom(s, t.path.clone())));
                v.push(item(g::INFO, "Properties", "", Act::PropertiesOf(t.path)));
            }
            Some(Row::Drive(n)) => {
                let Some(p) = self.st.drives.get(n).map(|d| d.path.clone()) else { return };
                v.push(item(g::TAB, "Open in new tab", "", Act::InTab(Place::Folder(p.clone()))));
                v.push(self.pin_item(&p));
                v.push(line());
                v.push(item(g::INFO, "Properties", "", Act::PropertiesOf(p)));
            }
            _ => {
                v.push(item(g::ADD, "New workspace", "", Act::NewSpace));
                if self.st.usual.iter().any(|u| !self.st.shelf.pinned(&self.st.usual, &u.path)) {
                    v.push(item(g::PIN, "Pin the usual folders again", "", Act::UsualPins));
                }
                v.push(line());
                v.push(item(g::SIDE, "Hide this side", "Ctrl B", Act::Side));
            }
        }
        self.open_menu(v, x, y);
    }
    pub(super) fn tab_menu(&mut self, i: usize, x: f32, y: f32) {
        let Some(place) = self.st.tabs.get(i).map(|t| t.place.clone()) else { return };
        let mut v = vec![item(g::ADD, "New tab", "Ctrl T", Act::NewTab), item(g::TAB, "The same in another tab", "", Act::InTab(place.clone()))];
        if let Some(p) = place.folder() {
            v.push(self.pin_item(p));
        }
        v.push(line());
        if !self.closed.is_empty() {
            v.push(item(g::UNDO, "Open the last closed tab", "Ctrl Shift T", Act::Reopen));
        }
        if self.st.tabs.len() > 1 {
            v.push(item(g::LESS, "Close the others", "", Act::CloseOthers(i)));
        }
        v.push(item(g::CLOSE, "Close", "Ctrl W", Act::CloseTab(i)));
        self.open_menu(v, x, y);
    }
    /// Keys while a menu is open. Returns whether that was all they are for.
    pub(super) fn key_menu(&mut self, k: VIRTUAL_KEY) -> bool {
        let Some(m) = &mut self.menu else { return false };
        let n = m.panel.spots.len();
        match k {
            VK_DOWN | VK_UP if n > 0 => {
                let to = match m.at {
                    Some(a) if k == VK_DOWN => (a + 1) % n,
                    Some(a) => (a + n - 1) % n,
                    None if k == VK_DOWN => 0,
                    None => n - 1,
                };
                m.at = Some(to);
                let s = &m.panel.spots[to];
                let _ = m.panel.hover.go(s.r.scale(self.k), s.glow * self.k, quick(self.st.motion.follow()), self.st.motion.content_out());
                true
            }
            VK_RETURN if m.at.is_some() => {
                let act = m.at.and_then(|a| m.panel.spots.get(a)).map(|s| s.act.clone());
                self.close_menu();
                if let Some(a) = act {
                    self.act(a);
                }
                true
            }
            // They are only held for what comes with them.
            VK_SHIFT | VK_CONTROL | VK_MENU => true,
            _ => {
                self.close_menu();
                k == VK_ESCAPE
            }
        }
    }
    /// The menu of what is selected, or of the folder.
    pub(super) fn menu_by_key(&mut self) -> bool {
        if let Some(p) = self.st.paper().filter(|_| self.st.beside.is_some()) {
            let (d, (x, y, h)) = (self.panel(Isle::Details), p.spot(p.note.caret));
            let y = (d.at.y + PEEK + y + h - d.scroll.target()).clamp(d.at.y + 1.0, d.at.bottom() - 1.0);
            let x = d.at.x + p.x + x;
            self.context((x * self.k) as i32, (y * self.k) as i32);
            return true;
        }
        let v = self.view();
        let at = self.st.tab().focus.filter(|f| self.st.tab().sel.contains(f) && self.st.page().is_none());
        let (x, y) = match at {
            Some(f) => {
                self.reveal(f, None);
                self.st.grid(v.w).item(f).offset(v.x, v.y - self.files.scroll.target()).center_point()
            }
            // Where no file is: the last bit of the view.
            None => (v.right() - 16.0, v.bottom() - 3.0),
        };
        self.context((x * self.k) as i32, (y * self.k) as i32);
        true
    }

    // ---- a note next to the files ----

    /// Look into the file that is selected, if there is one and somebody can see it.
    pub(super) fn want_peek(&mut self) {
        self.quiet();
        self.renew_beside();
        let t = self.st.tab();
        let sel = t.selected();
        let one = match sel[..] {
            [e] if self.st.kept.details && self.st.prefs.previews => look::kind(e).filter(|k| !matches!(k, look::Kind::Film | look::Kind::Sound)).map(|k| (k, e.path.clone(), e.modified)),
            _ => None,
        };
        let Some((kind, path, modified)) = one else {
            self.look_turn.next();
            self.st.peek = None;
            return;
        };
        let old = self.st.peek.take().filter(|k| k.path == path);
        let stale = old.as_ref().is_none_or(|k| k.modified != modified);
        if stale {
            look::look(&self.link, &self.look_turn, kind, path.clone(), modified);
        }
        // An older version is better than nothing, for a moment.
        let (body, cut) = old.map_or((None, false), |k| (k.body, k.cut));
        self.st.peek = Some(Peek { path, modified, body, cut, stale, y: PEEK });
    }
    pub(super) fn lay_peek(&mut self) {
        if self.st.beside.is_some() {
            return self.lay_beside();
        }
        let w = self.panel(Isle::Details).at.w;
        let sh = self.gfx.shared.clone();
        match &mut self.st.peek {
            Some(Peek { path, body: Some(Ok(Body::Note(p))), .. }) => p.lay(&sh, w, path),
            Some(Peek { body: Some(Ok(Body::Code(p))), .. }) => p.lay(&sh, w - 36.0),
            _ => {}
        }
    }
    pub(super) fn on_peek(&self, x: f32, y: f32) -> Option<On> {
        let (x, y) = self.panel(Isle::Details).inside(x, y);
        if let Some(p) = self.st.paper().filter(|_| self.st.beside.is_some()) {
            return (y >= PEEK && y < PEEK + p.high).then(|| p.on(x - p.x, y - PEEK));
        }
        let k = self.st.peek.as_ref()?;
        let Some(Ok(Body::Note(p))) = &k.body else { return None };
        (y >= k.y && y < k.y + p.high).then(|| p.on(x - p.x, y - k.y))
    }
    fn write_beside(&mut self, at: Pos) {
        self.begin_beside(Some(at));
        if self.st.beside.is_some() {
            self.down = Some(Down::Page);
        }
    }
    pub(super) fn press_peek(&mut self, x: f32, y: f32, twice: bool) {
        let Some(on) = self.on_peek(x, y) else {
            // Below a short note is where somebody goes on writing.
            let low = self.panel(Isle::Details).inside(x, y).1;
            if let Some(Peek { body: Some(Ok(Body::Note(p))), cut: false, .. }) = &self.st.peek {
                if low >= PEEK {
                    let end = p.note.last();
                    return self.write_beside(end);
                }
            }
            // Everything else in there is only to be seen.
            if twice && self.st.peek.is_some() {
                self.act(Act::Open);
            }
            return;
        };
        let Some(path) = self.st.peek.as_ref().map(|k| k.path.clone()) else { return };
        match on {
            On::Task(i) => {
                // All of the note, not only what is shown of it.
                let done = Note::read(&path).and_then(|mut n| {
                    n.tick(i);
                    n.save(&path)
                });
                match done {
                    Ok(_) => self.load(),
                    Err(e) => self.say(format!("Not saved. {e}"), false),
                }
            }
            On::Link(To::Note(n), _) if self.st.vault.root == vault::root(&path) && self.st.vault.find(&n, &path).is_none() => {
                self.say(format!("There is no note \"{n}\" yet. Open this one to make it"), false);
            }
            On::Link(to, _) => self.follow(to, path, false),
            // A click into the words is where the caret goes.
            On::Text(at) => self.write_beside(at),
        }
    }
}

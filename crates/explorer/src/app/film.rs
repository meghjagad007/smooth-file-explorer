//! A film or a piece of music, played in the details.
use super::*;
use crate::look;
use windows::Foundation::{Size, TimeSpan};
use windows::Media::Playback::{MediaPlaybackState, MediaPlayer};

pub struct Player {
    path: PathBuf,
    of: MediaPlayer,
    /// Where a film is seen.
    face: SpriteVisual,
}
impl Drop for Player {
    fn drop(&mut self) {
        if let Ok(p) = self.face.Parent() {
            let _ = p.Children().and_then(|c| c.Remove(&self.face));
        }
        let _ = self.of.Close();
    }
}
fn secs(t: Result<TimeSpan>) -> f32 {
    t.map_or(0.0, |t| t.Duration as f32 / 1e7)
}

impl App {
    /// What is selected is no longer what plays.
    pub(super) fn quiet(&mut self) {
        let sel = self.st.tab().selected();
        let one = match sel[..] {
            [e] if self.st.kept.details => Some(e.path.clone()),
            _ => None,
        };
        if self.st.film.as_ref().is_some_and(|f| Some(&f.path) != one.as_ref()) {
            self.hush();
        }
    }
    /// Stop, and let go of the file.
    pub(super) fn hush(&mut self) {
        self.player = None;
        if self.st.film.take().is_some() {
            self.dirty.insert(Isle::Details);
        }
    }
    pub(super) fn play(&mut self) {
        let Some(path) = self.st.tab().selected().first().map(|e| e.path.clone()) else { return };
        if self.st.film.is_none() {
            self.st.film = Some(Film { path: path.clone(), on: true, at: 0.0, long: 0.0 });
            look::player(&self.link, path);
        } else if let (Some(p), Some(f)) = (&self.player, &mut self.st.film) {
            if f.on {
                let _ = p.of.Pause();
            } else {
                if f.long > 0.0 && f.at >= f.long - 0.15 {
                    let _ = p.of.PlaybackSession().and_then(|s| s.SetPosition(TimeSpan { Duration: 0 }));
                }
                let _ = p.of.Play();
            }
            f.on = !f.on;
            self.after(100);
        }
        self.dirty.insert(Isle::Details);
    }
    pub(super) fn player_came(&mut self, path: PathBuf, made: std::result::Result<MediaPlayer, String>) {
        if self.st.film.as_ref().is_none_or(|f| f.path != path) {
            return;
        }
        let ready = made.and_then(|of| {
            let show = || -> Result<Player> {
                let c = &self.gfx.compositor;
                let face = c.CreateSpriteVisual()?;
                face.SetBrush(&c.CreateSurfaceBrushWithSurface(&of.GetSurface(c)?.CompositionSurface()?)?)?;
                self.panel(Isle::Details).scroller.Children()?.InsertAtTop(&face)?;
                of.Play()?;
                Ok(Player { path: path.clone(), of: of.clone(), face })
            };
            show().map_err(|e| e.message().to_string())
        });
        match ready {
            Ok(p) => {
                self.player = Some(p);
                self.after(60);
            }
            Err(e) => {
                self.st.film = None;
                self.say(format!("This cannot be played here. {e}"), false);
            }
        }
        self.dirty.insert(Isle::Details);
    }
    /// How far it is. Asked for only while it plays.
    pub(super) fn follow_film(&mut self) {
        let (Some(p), Some(f)) = (&self.player, &mut self.st.film) else { return };
        if !f.on {
            return;
        }
        let Ok(s) = p.of.PlaybackSession() else { return };
        (f.at, f.long) = (secs(s.Position()), secs(s.NaturalDuration()));
        if f.long > 0.0 && f.at >= f.long - 0.05 && s.PlaybackState().is_ok_and(|s| s == MediaPlaybackState::Paused) {
            f.on = false;
        } else {
            self.after(150);
        }
        self.dirty.insert(Isle::Details);
    }
    /// Go to where the line was pressed.
    pub(super) fn seek_film(&mut self) {
        let p = self.panel(Isle::Details);
        let Some(r) = p.spots.iter().find(|s| s.act == Act::Seek).map(|s| s.r) else { return };
        let part = ((self.pressed.0 - p.at.x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0);
        if let (Some(p), Some(f)) = (&self.player, &mut self.st.film) {
            f.at = f.long * part;
            let _ = p.of.PlaybackSession().and_then(|s| s.SetPosition(TimeSpan { Duration: (f.at * 1e7) as i64 }));
        }
        self.dirty.insert(Isle::Details);
    }
    /// The film covers its own picture.
    pub(super) fn place_film(&self) {
        let Some(p) = &self.player else { return };
        let wide = |s: &windows::Media::Playback::MediaPlaybackSession| Ok::<_, Error>((s.NaturalVideoWidth()? as f32, s.NaturalVideoHeight()? as f32));
        let Some((w, h)) = p.of.PlaybackSession().and_then(|s| wide(&s)).ok().filter(|s| s.0 > 0.0 && s.1 > 0.0 && self.st.film.as_ref().is_some_and(|f| f.path == p.path)) else {
            let _ = p.face.SetIsVisible(false);
            return;
        };
        let at = self.panel(Isle::Details).at;
        let room = show_room(at.w, at.h);
        let k = (room.w / w).min(room.h / h);
        let r = room.center(w * k, h * k).scale(self.k);
        let place = || -> Result<()> {
            let c = &self.gfx.compositor;
            p.of.SetSurfaceSize(Size { Width: r.w.round(), Height: r.h.round() })?;
            p.face.SetSize(Vector2 { X: r.w, Y: r.h })?;
            p.face.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
            let geo = c.CreateRoundedRectangleGeometry()?;
            geo.SetSize(Vector2 { X: r.w, Y: r.h })?;
            geo.SetCornerRadius(Vector2 { X: 12.0 * self.k, Y: 12.0 * self.k })?;
            p.face.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
            p.face.SetIsVisible(true)
        };
        let _ = place();
    }
}

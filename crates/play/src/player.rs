use std::path::Path;
use std::sync::Arc;
use windows::core::*;
use windows::Foundation::{Size, TimeSpan, TypedEventHandler};
use windows::Media::Core::{ISingleSelectMediaTrackList, MediaSource};
use windows::Media::MediaPlaybackType;
use windows::Media::Playback::*;
use windows::UI::Composition::{CompositionStretch, Compositor, ContainerVisual, SpriteVisual};
use windows_numerics::{Vector2, Vector3};

/// What the player tells, from a thread of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// It is ready, and this large. Without pictures the size is nothing.
    Opened(u32, u32),
    /// Windows cannot play it, or not any more.
    Failed,
    /// It plays, or it stands still.
    Playing(bool),
    /// The picture that was asked for is there. Pass it on to [`Player::arrived`].
    Arrived,
    Ended,
}

pub struct Player {
    player: MediaPlayer,
    tell: Arc<dyn Fn(News) + Send + Sync>,
    size: (u32, u32),
    screen: Option<(SpriteVisual, MediaPlayerSurface)>,
    /// For watching rather than for editing.
    film: bool,
    item: Option<MediaPlaybackItem>,
    /// A jump is on its way, and where to go after it.
    jumping: bool,
    next: Option<f64>,
}

impl Player {
    /// For watching: the keys for music and whatever shows what is playing can stop it and let it go on.
    pub fn film(tell: impl Fn(News) + Send + Sync + 'static) -> Result<Player> {
        let mut p = Player::new(tell)?;
        p.player.CommandManager()?.SetIsEnabled(true)?;
        p.film = true;
        Ok(p)
    }
    pub fn new(tell: impl Fn(News) + Send + Sync + 'static) -> Result<Player> {
        let player = MediaPlayer::new()?;
        player.SetAutoPlay(false)?;
        player.SetAudioCategory(MediaPlayerAudioCategory::Movie)?;
        // The keys for music belong to the music.
        player.CommandManager()?.SetIsEnabled(false)?;
        let tell: Arc<dyn Fn(News) + Send + Sync> = Arc::new(tell);
        let t = tell.clone();
        player.MediaOpened(&TypedEventHandler::new(move |p: Ref<MediaPlayer>, _| {
            let s = p.ok()?.PlaybackSession()?;
            t(News::Opened(s.NaturalVideoWidth().unwrap_or(0), s.NaturalVideoHeight().unwrap_or(0)));
            Ok(())
        }))?;
        let t = tell.clone();
        player.MediaFailed(&TypedEventHandler::new(move |_, _| {
            t(News::Failed);
            Ok(())
        }))?;
        let t = tell.clone();
        player.MediaEnded(&TypedEventHandler::new(move |_, _| {
            t(News::Ended);
            Ok(())
        }))?;
        let s = player.PlaybackSession()?;
        let t = tell.clone();
        s.SeekCompleted(&TypedEventHandler::new(move |_, _| {
            t(News::Arrived);
            Ok(())
        }))?;
        let t = tell.clone();
        s.PlaybackStateChanged(&TypedEventHandler::new(move |s: Ref<MediaPlaybackSession>, _| {
            match s.ok()?.PlaybackState()? {
                MediaPlaybackState::Playing => t(News::Playing(true)),
                MediaPlaybackState::Paused | MediaPlaybackState::None => t(News::Playing(false)),
                // Between two of them for a moment.
                _ => {}
            }
            Ok(())
        }))?;
        Ok(Player { player, tell, size: (0, 0), screen: None, film: false, item: None, jumping: false, next: None })
    }
    /// Load a file and show its first picture. How that went comes as [`News`].
    pub fn open(&mut self, file: &Path) {
        (self.jumping, self.next, self.size) = (false, None, (0, 0));
        self.item = None;
        let r = (|| -> Result<()> {
            let source = MediaSource::CreateFromStream(&crate::file(file)?, crate::kind(file))?;
            if !self.film {
                return self.player.SetSource(&source);
            }
            let item = MediaPlaybackItem::Create(&source)?;
            let d = item.GetDisplayProperties()?;
            d.SetType(MediaPlaybackType::Video)?;
            d.VideoProperties()?.SetTitle(&HSTRING::from(file.file_stem().unwrap_or_default()))?;
            item.ApplyDisplayProperties(&d)?;
            self.player.SetSource(&item)?;
            self.item = Some(item);
            Ok(())
        })();
        if r.is_err() {
            (self.tell)(News::Failed);
        }
    }
    /// Let go of the file.
    pub fn close(&mut self) {
        let _ = self.player.SetSource(None::<&IMediaPlaybackSource>);
        (self.size, self.item) = ((0, 0), None);
    }
    pub fn play(&self) {
        let _ = self.player.Play();
    }
    pub fn pause(&self) {
        let _ = self.player.Pause();
    }
    /// In seconds.
    pub fn position(&self) -> f64 {
        self.player.PlaybackSession().and_then(|s| s.Position()).map_or(0.0, |t| t.Duration as f64 / 1e7)
    }
    /// Show what is on screen at this time. While one picture is on its way only the last wish is kept, so that dragging
    /// is as quick as the computer and never lags behind.
    pub fn seek(&mut self, t: f64) {
        if self.jumping {
            self.next = Some(t);
            return;
        }
        let at = TimeSpan { Duration: (t.max(0.0) * 1e7).round() as i64 };
        self.jumping = self.player.PlaybackSession().and_then(|s| s.SetPosition(at)).is_ok();
    }
    /// After [`News::Arrived`]. `true` once it is where it was sent last.
    pub fn arrived(&mut self) -> bool {
        self.jumping = false;
        match self.next.take() {
            Some(t) => {
                self.seek(t);
                false
            }
            None => true,
        }
    }
    /// It is on its way to another moment, so its position means nothing.
    pub fn busy(&self) -> bool {
        self.jumping
    }
    /// In seconds; nothing before it is ready, or for what never ends.
    pub fn length(&self) -> f64 {
        self.player.PlaybackSession().and_then(|s| s.NaturalDuration()).map_or(0.0, |t| t.Duration as f64 / 1e7)
    }
    /// 1 is as it was recorded. A new file begins with that again.
    pub fn speed(&self, v: f64) {
        let _ = self.player.PlaybackSession().and_then(|s| s.SetPlaybackRate(v));
    }
    /// Begin again at the end.
    pub fn repeat(&self, on: bool) {
        let _ = self.player.SetIsLoopingEnabled(on);
    }
    /// The sound tracks of a film, by name or language, and which one is heard.
    pub fn tracks(&self) -> (Vec<String>, usize) {
        let read = || -> Result<(Vec<String>, usize)> {
            let list = self.item.as_ref().ok_or(Error::empty())?.AudioTracks()?;
            let name = |i: u32| -> Result<String> {
                let t = list.GetAt(i)?;
                let label = t.Label()?.to_string();
                Ok(if label.is_empty() { t.Language()?.to_string() } else { label })
            };
            let names = (0..list.Size()?).map(|i| name(i).unwrap_or_default()).collect();
            Ok((names, list.cast::<ISingleSelectMediaTrackList>()?.SelectedIndex()?.max(0) as usize))
        };
        read().unwrap_or_default()
    }
    pub fn track(&self, i: usize) {
        let _ = self.item.as_ref().and_then(|t| t.AudioTracks().ok()?.cast::<ISingleSelectMediaTrackList>().ok()?.SetSelectedIndex(i as i32).ok());
    }
    /// From 0 to 1.
    pub fn volume(&self, v: f64) {
        let _ = self.player.SetVolume(v.clamp(0.0, 1.0));
    }
    /// The size of the pictures, from [`News::Opened`].
    pub fn sized(&mut self, size: (u32, u32)) {
        self.size = size;
    }
    /// Put the pictures on a visual of `room` pixels, whole and in the middle.
    pub fn show(&mut self, compositor: &Compositor, on: &ContainerVisual, room: (f32, f32), radius: f32) -> Result<()> {
        if self.size.0 == 0 || self.size.1 == 0 || room.0 < 1.0 || room.1 < 1.0 {
            return self.hide();
        }
        let k = (room.0 / self.size.0 as f32).min(room.1 / self.size.1 as f32);
        let (w, h) = ((self.size.0 as f32 * k).round().max(1.0), (self.size.1 as f32 * k).round().max(1.0));
        // No more points than there are on screen.
        self.player.SetSurfaceSize(Size { Width: w, Height: h })?;
        if self.screen.as_ref().is_none_or(|s| s.0.Parent().ok().as_ref() != Some(on)) {
            self.hide()?;
            let surface = self.player.GetSurface(compositor)?;
            let brush = compositor.CreateSurfaceBrushWithSurface(&surface.CompositionSurface()?)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            let sprite = compositor.CreateSpriteVisual()?;
            sprite.SetBrush(&brush)?;
            on.Children()?.InsertAtBottom(&sprite)?;
            self.screen = Some((sprite, surface));
        }
        if let Some((sprite, _)) = &self.screen {
            sprite.SetSize(Vector2 { X: w, Y: h })?;
            sprite.SetOffset(Vector3 { X: ((room.0 - w) / 2.0).round(), Y: ((room.1 - h) / 2.0).round(), Z: 0.0 })?;
            let r = Vector2 { X: radius, Y: radius };
            sprite.SetClip(&compositor.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, r, r, r, r)?)?;
        }
        Ok(())
    }
    /// Take the pictures off the screen again.
    pub fn hide(&mut self) -> Result<()> {
        if let Some((sprite, surface)) = self.screen.take() {
            if let Ok(p) = sprite.Parent() {
                p.Children()?.Remove(&sprite)?;
            }
            surface.Close()?;
        }
        Ok(())
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.hide();
        let _ = self.player.Close();
    }
}

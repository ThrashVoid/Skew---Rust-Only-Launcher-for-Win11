use std::path::Path;
use std::sync::Arc;
use windows::core::*;
use windows::Foundation::{Size, TimeSpan, TypedEventHandler};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::*;
use windows::Storage::Streams::IRandomAccessStream;
use windows::Win32::System::WinRT::CreateRandomAccessStreamOnFile;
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
    /// A jump is on its way, and where to go after it.
    jumping: bool,
    next: Option<f64>,
}

impl Player {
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
        Ok(Player { player, tell, size: (0, 0), screen: None, jumping: false, next: None })
    }
    /// Load a file and show its first picture. How that went comes as [`News`].
    pub fn open(&mut self, file: &Path) {
        (self.jumping, self.next, self.size) = (false, None, (0, 0));
        let r = (|| -> Result<()> {
            // Only for reading, whatever happens.
            let stream: IRandomAccessStream = unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(file), 0) }?;
            let kind = match file.extension().map(|e| e.to_ascii_lowercase()).and_then(|e| e.into_string().ok()).as_deref() {
                Some("mp4" | "m4v" | "m4a") => h!("video/mp4"),
                Some("mov" | "qt") => h!("video/quicktime"),
                _ => h!(""),
            };
            self.player.SetSource(&MediaSource::CreateFromStream(&stream, kind)?)
        })();
        if r.is_err() {
            (self.tell)(News::Failed);
        }
    }
    /// Let go of the file.
    pub fn close(&mut self) {
        let _ = self.player.SetSource(None::<&IMediaPlaybackSource>);
        self.size = (0, 0);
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

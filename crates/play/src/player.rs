use skew_platform::slow::note;
use skew_platform::util::thread;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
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

/// A job for the thread of the player.
type Job = Box<dyn FnOnce(&mut Inside) + Send>;

/// The first video on a computer that has just started makes Windows load all it has for them, which can take seconds.
/// So everything that may have to wait happens on a thread of its own, one after the other, and nothing here does.
pub struct Player {
    jobs: Sender<Job>,
    shared: Arc<Shared>,
    size: (u32, u32),
    screen: Option<SpriteVisual>,
    /// A jump is on its way, and where to go after it.
    jumping: bool,
    next: Option<f64>,
}
/// What both sides know.
struct Shared {
    tell: Box<dyn Fn(News) + Send + Sync>,
    /// The file that is wanted and the one Windows was given, counted. While they differ there is no news.
    wanted: AtomicU64,
    given: AtomicU64,
    /// The one that is ready.
    ready: AtomicU64,
    session: OnceLock<MediaPlaybackSession>,
    item: Mutex<Option<MediaPlaybackItem>>,
    length: Mutex<f64>,
    tracks: Mutex<(Vec<String>, usize)>,
    /// The size of the pictures on screen, unless the player has it already.
    room: Mutex<Option<Size>>,
}
/// What belongs to the thread.
struct Inside {
    /// None on a Windows without media features.
    player: Option<MediaPlayer>,
    surface: Option<MediaPlayerSurface>,
    shared: Arc<Shared>,
    film: bool,
}

const NOBODY: u64 = u64::MAX;

impl Shared {
    fn news(&self, n: News) {
        if self.wanted.load(SeqCst) == self.given.load(SeqCst) {
            (self.tell)(n);
        }
    }
    fn opened(&self, s: &MediaPlaybackSession) {
        *self.length.lock().unwrap() = s.NaturalDuration().map_or(0.0, |t| t.Duration as f64 / 1e7);
        let item = self.item.lock().unwrap().clone();
        *self.tracks.lock().unwrap() = item.and_then(|i| tracks(&i).ok()).unwrap_or_default();
        self.ready.store(self.given.load(SeqCst), SeqCst);
        self.news(News::Opened(s.NaturalVideoWidth().unwrap_or(0), s.NaturalVideoHeight().unwrap_or(0)));
    }
}
/// The sound tracks by name or language, and which one is heard.
fn tracks(item: &MediaPlaybackItem) -> Result<(Vec<String>, usize)> {
    let list = item.AudioTracks()?;
    let name = |i: u32| -> Result<String> {
        let t = list.GetAt(i)?;
        let label = t.Label()?.to_string();
        Ok(if label.is_empty() { t.Language()?.to_string() } else { label })
    };
    let names = (0..list.Size()?).map(|i| name(i).unwrap_or_default()).collect();
    Ok((names, list.cast::<ISingleSelectMediaTrackList>()?.SelectedIndex()?.max(0) as usize))
}

/// `film`: the keys for music and whatever shows what is playing can stop it. Otherwise they belong to the music.
fn make(shared: &Arc<Shared>, film: bool) -> Result<MediaPlayer> {
    let player = MediaPlayer::new()?;
    player.SetAutoPlay(false)?;
    player.SetAudioCategory(MediaPlayerAudioCategory::Movie)?;
    player.CommandManager()?.SetIsEnabled(film)?;
    let s = player.PlaybackSession()?;
    let _ = shared.session.set(s.clone());
    let t = shared.clone();
    player.MediaOpened(&TypedEventHandler::new(move |p: Ref<MediaPlayer>, _| {
        t.opened(&p.ok()?.PlaybackSession()?);
        Ok(())
    }))?;
    let t = shared.clone();
    player.MediaFailed(&TypedEventHandler::new(move |_, _| {
        t.news(News::Failed);
        Ok(())
    }))?;
    let t = shared.clone();
    player.MediaEnded(&TypedEventHandler::new(move |_, _| {
        t.news(News::Ended);
        Ok(())
    }))?;
    let t = shared.clone();
    s.SeekCompleted(&TypedEventHandler::new(move |_, _| {
        t.news(News::Arrived);
        Ok(())
    }))?;
    let t = shared.clone();
    s.PlaybackStateChanged(&TypedEventHandler::new(move |s: Ref<MediaPlaybackSession>, _| {
        match s.ok()?.PlaybackState()? {
            MediaPlaybackState::Playing => t.news(News::Playing(true)),
            MediaPlaybackState::Paused | MediaPlaybackState::None => t.news(News::Playing(false)),
            // Between two of them for a moment.
            _ => {}
        }
        Ok(())
    }))?;
    Ok(player)
}

impl Inside {
    fn open(&mut self, file: &Path) -> Result<()> {
        let player = self.player.as_ref().ok_or(Error::empty())?;
        let source = MediaSource::CreateFromStream(&crate::file(file)?, crate::kind(file))?;
        if !self.film {
            return player.SetSource(&source);
        }
        let item = MediaPlaybackItem::Create(&source)?;
        let d = item.GetDisplayProperties()?;
        d.SetType(MediaPlaybackType::Video)?;
        d.VideoProperties()?.SetTitle(&HSTRING::from(file.file_stem().unwrap_or_default()))?;
        item.ApplyDisplayProperties(&d)?;
        *self.shared.item.lock().unwrap() = Some(item.clone());
        player.SetSource(&item)
    }
    fn fit(&self) -> Result<()> {
        // Of many sizes in a row only the last one counts.
        let room = self.shared.room.lock().unwrap().take();
        match (&self.player, room) {
            (Some(p), Some(room)) => p.SetSurfaceSize(room),
            _ => Ok(()),
        }
    }
    fn show(&mut self, compositor: &Compositor, sprite: &SpriteVisual) -> Result<()> {
        self.fit()?;
        let player = self.player.as_ref().ok_or(Error::empty())?;
        let surface = note(|| "the surface of the player".into(), || player.GetSurface(compositor))?;
        let brush = compositor.CreateSurfaceBrushWithSurface(&surface.CompositionSurface()?)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        self.surface = Some(surface);
        sprite.SetBrush(&brush)
    }
    fn hide(&mut self) {
        if let Some(s) = self.surface.take() {
            let _ = s.Close();
        }
    }
}

impl Player {
    /// `first` is waited for on the thread of the player when it gets something to do, before Windows loads anything. A
    /// window should be done with its painting by then.
    ///
    /// For watching: the keys for music and whatever shows what is playing can stop it and let it go on.
    pub fn film(first: impl FnOnce() + Send + 'static, tell: impl Fn(News) + Send + Sync + 'static) -> Player {
        Player::make(first, tell, true)
    }
    /// The same for a part of something else, which nothing outside of it can stop.
    pub fn new(first: impl FnOnce() + Send + 'static, tell: impl Fn(News) + Send + Sync + 'static) -> Player {
        Player::make(first, tell, false)
    }
    fn make(first: impl FnOnce() + Send + 'static, tell: impl Fn(News) + Send + Sync + 'static, film: bool) -> Player {
        let (jobs, todo) = channel::<Job>();
        let shared = Arc::new(Shared {
            tell: Box::new(tell),
            wanted: 0.into(),
            given: 0.into(),
            ready: NOBODY.into(),
            session: OnceLock::new(),
            item: Mutex::default(),
            length: Mutex::default(),
            tracks: Mutex::default(),
            room: Mutex::default(),
        });
        let s = shared.clone();
        thread("player", move || {
            // Nothing is loaded before there is something to do.
            let Ok(begin) = todo.recv() else { return };
            first();
            let mut i = Inside { player: note(|| "making the player".into(), || make(&s, film)).ok(), surface: None, shared: s, film };
            for job in std::iter::once(begin).chain(todo) {
                note(|| "a job of the player".into(), || job(&mut i));
            }
            i.hide();
            if let Some(p) = i.player {
                let _ = p.Close();
            }
        });
        Player { jobs, shared, size: (0, 0), screen: None, jumping: false, next: None }
    }
    fn job(&self, f: impl FnOnce(&mut Inside) + Send + 'static) {
        let _ = self.jobs.send(Box::new(f));
    }
    fn tell(&self, f: impl FnOnce(&MediaPlayer) -> Result<()> + Send + 'static) {
        self.job(|i| {
            if let Some(p) = &i.player {
                let _ = f(p);
            }
        });
    }
    /// Load a file and show its first picture. How that went comes as [`News`].
    pub fn open(&mut self, file: &Path) {
        (self.jumping, self.next, self.size) = (false, None, (0, 0));
        let me = self.shared.wanted.fetch_add(1, SeqCst) + 1;
        let file = file.to_path_buf();
        self.job(move |i| {
            // Somebody has gone on to another one in the meantime.
            if i.shared.wanted.load(SeqCst) != me {
                return;
            }
            i.shared.given.store(me, SeqCst);
            if note(|| "opening the file".into(), || i.open(&file)).is_err() {
                i.shared.news(News::Failed);
            }
        });
    }
    /// Let go of the file.
    pub fn close(&mut self) {
        (self.jumping, self.next, self.size) = (false, None, (0, 0));
        let me = self.shared.wanted.fetch_add(1, SeqCst) + 1;
        self.job(move |i| {
            i.shared.given.store(me, SeqCst);
            *i.shared.item.lock().unwrap() = None;
            if let Some(p) = &i.player {
                let _ = p.SetSource(None::<&IMediaPlaybackSource>);
            }
        });
    }
    pub fn play(&self) {
        self.tell(|p| p.Play());
    }
    pub fn pause(&self) {
        self.tell(|p| p.Pause());
    }
    fn ready(&self) -> bool {
        self.shared.ready.load(SeqCst) == self.shared.wanted.load(SeqCst)
    }
    /// In seconds. Nothing before it is ready.
    pub fn position(&self) -> f64 {
        self.shared.session.get().filter(|_| self.ready()).and_then(|s| s.Position().ok()).map_or(0.0, |t| t.Duration as f64 / 1e7)
    }
    /// Show what is on screen at this time. While one picture is on its way only the last wish is kept, so that dragging
    /// is as quick as the computer and never lags behind.
    pub fn seek(&mut self, t: f64) {
        if self.jumping {
            self.next = Some(t);
            return;
        }
        self.jumping = true;
        let at = TimeSpan { Duration: (t.max(0.0) * 1e7).round() as i64 };
        self.job(move |i| {
            let gone = i.player.as_ref().is_some_and(|p| p.PlaybackSession().and_then(|s| s.SetPosition(at)).is_ok());
            if !gone {
                // Otherwise somebody would wait for it for ever.
                i.shared.news(News::Arrived);
            }
        });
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
        if self.ready() {
            *self.shared.length.lock().unwrap()
        } else {
            0.0
        }
    }
    /// 1 is as it was recorded. A new file begins with that again.
    pub fn speed(&self, v: f64) {
        self.tell(move |p| p.PlaybackSession()?.SetPlaybackRate(v));
    }
    /// Begin again at the end.
    pub fn repeat(&self, on: bool) {
        self.tell(move |p| p.SetIsLoopingEnabled(on));
    }
    /// The sound tracks of a film, by name or language, and which one was heard when it began.
    pub fn tracks(&self) -> (Vec<String>, usize) {
        if self.ready() {
            self.shared.tracks.lock().unwrap().clone()
        } else {
            Default::default()
        }
    }
    pub fn track(&self, i: usize) {
        self.job(move |inside| {
            let item = inside.shared.item.lock().unwrap().clone();
            let _ = item.and_then(|t| t.AudioTracks().ok()?.cast::<ISingleSelectMediaTrackList>().ok()?.SetSelectedIndex(i as i32).ok());
        });
    }
    /// From 0 to 1.
    pub fn volume(&self, v: f64) {
        self.tell(move |p| p.SetVolume(v.clamp(0.0, 1.0)));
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
        *self.shared.room.lock().unwrap() = Some(Size { Width: w, Height: h });
        if self.screen.as_ref().is_none_or(|s| s.Parent().ok().as_ref() != Some(on)) {
            self.hide()?;
            let sprite = compositor.CreateSpriteVisual()?;
            on.Children()?.InsertAtBottom(&sprite)?;
            self.screen = Some(sprite.clone());
            let c = compositor.clone();
            self.job(move |i| {
                let _ = i.show(&c, &sprite);
            });
        } else {
            self.job(|i| {
                let _ = i.fit();
            });
        }
        if let Some(sprite) = &self.screen {
            sprite.SetSize(Vector2 { X: w, Y: h })?;
            sprite.SetOffset(Vector3 { X: ((room.0 - w) / 2.0).round(), Y: ((room.1 - h) / 2.0).round(), Z: 0.0 })?;
            let r = Vector2 { X: radius, Y: radius };
            sprite.SetBorderMode(windows::UI::Composition::CompositionBorderMode::Soft)?;
            sprite.SetClip(&compositor.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, r, r, r, r)?)?;
        }
        Ok(())
    }
    /// Take the pictures off the screen again.
    pub fn hide(&mut self) -> Result<()> {
        if let Some(sprite) = self.screen.take() {
            self.job(|i| i.hide());
            if let Ok(p) = sprite.Parent() {
                p.Children()?.Remove(&sprite)?;
            }
        }
        Ok(())
    }
}
/// The thread ends by itself once it has nothing left to do. Nobody waits for it.
impl Drop for Player {
    fn drop(&mut self) {
        self.shared.wanted.store(NOBODY, SeqCst);
        let _ = self.hide();
    }
}

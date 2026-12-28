//! Tells Windows about a song as every music player does, but plays nothing, so it also works on a computer without
//! speakers. For the desktop test. `player.exe TITLE ARTIST SECONDS [PICTURE]`
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::*;
use windows::Storage::StorageFile;
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{factory, h, Result, HSTRING};

fn span(seconds: f64) -> TimeSpan {
    TimeSpan { Duration: (seconds * 1e7) as i64 }
}
fn tell(c: &SystemMediaTransportControls, at: f64, length: f64) -> Result<()> {
    let t = SystemMediaTransportControlsTimelineProperties::new()?;
    t.SetStartTime(span(0.0))?;
    t.SetMinSeekTime(span(0.0))?;
    t.SetEndTime(span(length))?;
    t.SetMaxSeekTime(span(length))?;
    t.SetPosition(span(at))?;
    c.UpdateTimelineProperties(&t)
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let title = args.next().unwrap_or_else(|| "Song".into());
    let artist = args.next().unwrap_or_else(|| "Nobody".into());
    let length = args.next().and_then(|s| s.parse().ok()).unwrap_or(90.0);
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    // The controls belong to a window, even to one that nobody ever sees.
    let window = unsafe { CreateWindowExW(Default::default(), h!("STATIC"), h!("player"), WS_OVERLAPPED, 0, 0, 0, 0, None, None, None, None)? };
    let c: SystemMediaTransportControls = unsafe { factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?.GetForWindow(window)? };
    c.SetIsEnabled(true)?;
    c.SetIsPlayEnabled(true)?;
    c.SetIsPauseEnabled(true)?;
    let show = c.DisplayUpdater()?;
    show.SetType(MediaPlaybackType::Music)?;
    show.MusicProperties()?.SetTitle(&HSTRING::from(title))?;
    show.MusicProperties()?.SetArtist(&HSTRING::from(artist))?;
    if let Some(p) = args.next() {
        let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(p))?.join()?;
        show.SetThumbnail(&RandomAccessStreamReference::CreateFromFile(&f)?)?;
    }
    show.Update()?;
    // Where it stands, and since when it has been going on from there.
    let place = Arc::new(Mutex::new((0.0f64, Some(Instant::now()))));
    let at = |p: &(f64, Option<Instant>)| p.0 + p.1.map_or(0.0, |t| t.elapsed().as_secs_f64());
    let here = place.clone();
    c.ButtonPressed(&TypedEventHandler::new(move |c: windows_core::Ref<SystemMediaTransportControls>, e: windows_core::Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
        let plays = e.ok()?.Button()? == SystemMediaTransportControlsButton::Play;
        println!("asked to {}", if plays { "play" } else { "pause" });
        let mut p = here.lock().unwrap();
        *p = (at(&p), plays.then(Instant::now));
        c.ok()?.SetPlaybackStatus(if plays { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
        tell(c.ok()?, p.0, length)
    }))?;
    c.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |c: windows_core::Ref<SystemMediaTransportControls>, e: windows_core::Ref<PlaybackPositionChangeRequestedEventArgs>| {
        let to = e.ok()?.RequestedPlaybackPosition()?.Duration as f64 / 1e7;
        println!("asked to go to {to}");
        let mut p = place.lock().unwrap();
        *p = (to, p.1.map(|_| Instant::now()));
        tell(c.ok()?, to, length)
    }))?;
    c.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    tell(&c, 0.0, length)?;
    println!("playing");
    let begun = Instant::now();
    while begun.elapsed().as_secs_f64() < length {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&m) };
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

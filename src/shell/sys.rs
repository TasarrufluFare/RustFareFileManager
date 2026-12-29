//! Çubuğun ve widget'ların gösterdiği sistem bilgisi: medya oturumu, ses düzeyi, CPU, disk; küçük kayıt defteri yardımcıları.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{w, Interface, Result, PCWSTR};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::platform::win::wide;

#[derive(Clone, Default)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_control: bool,
    /// Saniye; uygulama bildirmiyorsa `length` 0.
    pub pos: f64,
    pub length: f64,
    position_at: Option<Instant>,
    /// Kapak: (genişlik, yükseklik, BGRA). Parça değişince `art_id` artar.
    pub art: Option<Arc<(u32, u32, Vec<u8>)>>,
    pub art_id: u32,
}

impl Media {
    pub fn position(&self) -> f64 {
        let elapsed = self.position_at.map_or(0.0, |at| at.elapsed().as_secs_f64());
        (self.pos + elapsed).min(self.length)
    }
}

pub enum MediaCmd {
    Toggle,
    Next,
    Prev,
    /// Saniye
    Seek(f64),
}

pub struct MediaWatch {
    pub now: Arc<Mutex<Option<Media>>>,
    tx: Sender<MediaMessage>,
}

enum MediaMessage {
    Refresh,
    Command(MediaCmd),
    Stop,
}

#[derive(Clone)]
struct MediaWake {
    tx: Sender<MediaMessage>,
    queued: Arc<AtomicBool>,
    art_dirty: Arc<AtomicBool>,
}

impl MediaWake {
    fn notify(&self) -> Result<()> {
        if !self.queued.swap(true, Ordering::Relaxed) {
            let _ = self.tx.send(MediaMessage::Refresh);
        }
        Ok(())
    }

    fn notify_track(&self) -> Result<()> {
        self.art_dirty.store(true, Ordering::Relaxed);
        self.notify()
    }
}

struct MediaEvents {
    manager: Manager,
    current: Option<i64>,
    sessions: Option<i64>,
}

impl MediaEvents {
    fn new(manager: Manager, wake: &MediaWake) -> Self {
        let current = wake.clone();
        let sessions = wake.clone();
        Self {
            current: manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| current.notify())).ok(),
            sessions: manager.SessionsChanged(&TypedEventHandler::new(move |_, _| sessions.notify())).ok(),
            manager,
        }
    }
}

impl Drop for MediaEvents {
    fn drop(&mut self) {
        if let Some(token) = self.current {
            let _ = self.manager.RemoveCurrentSessionChanged(token);
        }
        if let Some(token) = self.sessions {
            let _ = self.manager.RemoveSessionsChanged(token);
        }
    }
}

struct SessionEvents {
    session: Session,
    media: Option<i64>,
    playback: Option<i64>,
    timeline: Option<i64>,
}

impl SessionEvents {
    fn new(session: Session, wake: &MediaWake) -> Self {
        let media = wake.clone();
        let playback = wake.clone();
        let timeline = wake.clone();
        Self {
            media: session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| media.notify_track())).ok(),
            playback: session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| playback.notify())).ok(),
            timeline: session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| timeline.notify())).ok(),
            session,
        }
    }

    fn needs_polling(&self) -> bool {
        self.media.is_none() || self.playback.is_none() || self.timeline.is_none()
    }
}

impl Drop for SessionEvents {
    fn drop(&mut self) {
        if let Some(token) = self.media {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

impl MediaWatch {
    /// Çalan medyayı arka planda izler; değişince `notify` penceresine `msg` gönderir.
    pub fn start(notify: HWND, msg: u32) -> Self {
        let now = Arc::new(Mutex::new(None));
        let (tx, rx) = channel();
        let wake = MediaWake {
            tx: tx.clone(),
            queued: Arc::new(AtomicBool::new(false)),
            art_dirty: Arc::new(AtomicBool::new(false)),
        };
        let (out, hwnd) = (now.clone(), notify.0 as isize);
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mut events = None;
            let mut watched: Option<SessionEvents> = None;
            let mut next_request = Instant::now();
            let mut last: Option<Media> = None;
            loop {
                if events.is_none() && Instant::now() >= next_request {
                    events = Manager::RequestAsync().and_then(|o| o.join()).ok().map(|m| MediaEvents::new(m, &wake));
                    next_request = Instant::now() + Duration::from_secs(5);
                }
                let session = events.as_ref().and_then(|e| e.manager.GetCurrentSession().ok());
                let changed_session = watched.as_ref().map(|w| &w.session) != session.as_ref();
                if changed_session {
                    watched = session.clone().map(|s| SessionEvents::new(s, &wake));
                }
                let art_dirty = wake.art_dirty.swap(false, Ordering::Relaxed)
                    || changed_session || watched.as_ref().is_some_and(|w| w.media.is_none());
                let cur = if events.is_some() {
                    session.as_ref().and_then(|s| read_media(s, last.as_ref(), art_dirty).ok()).filter(|m| !m.title.is_empty())
                } else {
                    spotify_media()
                };
                let same = match (&cur, &last) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.title == b.title && a.artist == b.artist && a.playing == b.playing
                        && a.can_control == b.can_control && a.art_id == b.art_id && a.length == b.length
                        && (a.position() - b.position()).abs() < 0.5,
                    _ => false,
                };
                if !same {
                    *out.lock().unwrap() = cur.clone();
                    let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), msg, WPARAM(0), LPARAM(0)) };
                    last = cur;
                }
                let polling = events.as_ref().is_none_or(|e| e.current.is_none() || e.sessions.is_none())
                    || watched.as_ref().is_some_and(SessionEvents::needs_polling);
                let message = if polling {
                    rx.recv_timeout(Duration::from_secs(1))
                } else {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                };
                match message {
                    Ok(MediaMessage::Refresh) => wake.queued.store(false, Ordering::Relaxed),
                    Ok(MediaMessage::Command(c)) => {
                        if let Some(s) = session {
                            let _ = match c {
                                MediaCmd::Toggle => s.TryTogglePlayPauseAsync(),
                                MediaCmd::Next => s.TrySkipNextAsync(),
                                MediaCmd::Prev => s.TrySkipPreviousAsync(),
                                MediaCmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * 1e7) as i64),
                            }
                            .and_then(|o| o.join());
                        }
                        // Uygulama yeni durumunu bildirsin.
                        std::thread::sleep(Duration::from_millis(120));
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Ok(MediaMessage::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Self { now, tx }
    }

    pub fn send(&self, c: MediaCmd) {
        let _ = self.tx.send(MediaMessage::Command(c));
    }
}

impl Drop for MediaWatch {
    fn drop(&mut self) {
        let _ = self.tx.send(MediaMessage::Stop);
    }
}

fn secs(t: TimeSpan) -> f64 {
    t.Duration as f64 / 1e7
}

fn read_media(s: &Session, last: Option<&Media>, art_dirty: bool) -> Result<Media> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let mut m = Media { title: p.Title()?.to_string(), artist: p.Artist()?.to_string(), can_control: true, ..Default::default() };
    m.playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
    if let Ok(t) = s.GetTimelineProperties() {
        m.length = secs(t.EndTime()?) - secs(t.StartTime()?);
        m.pos = secs(t.Position()?);
        if m.playing {
            // Uygulamalar konumu seyrek bildirir: son bildirimden beri geçen süreyi ekle.
            let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
            let ago = (ticks(now) as i64 - t.LastUpdatedTime()?.UniversalTime) as f64 / 1e7;
            if (0.0..86_400.0).contains(&ago) {
                m.pos += ago;
            }
            m.position_at = Some(Instant::now());
        }
        m.pos = m.pos.clamp(0.0, m.length.max(0.0));
    }
    if let Some(previous) = last.filter(|l| !art_dirty && l.title == m.title && l.artist == m.artist) {
        (m.art, m.art_id) = (previous.art.clone(), previous.art_id);
    } else {
        let pixels = cover(&p.Thumbnail()).ok();
        let previous_art = last.and_then(|l| l.art.as_ref());
        let id = last.map_or(0, |l| l.art_id);
        if pixels.as_ref() == previous_art.map(Arc::as_ref) {
            (m.art, m.art_id) = (previous_art.cloned(), id);
        } else {
            (m.art, m.art_id) = (pixels.map(Arc::new), id.wrapping_add(1));
        }
    }
    Ok(m)
}

fn is_spotify(exe: &std::path::Path) -> bool {
    exe.file_name().is_some_and(|name| name.eq_ignore_ascii_case("Spotify.exe"))
}

/// GSMTC çalışmıyorsa Spotify'ın ses oturumu uygulamayı, pencere başlığı parçayı belirtir.
fn spotify_media() -> Option<Media> {
    let sessions = unsafe {
        let manager: IAudioSessionManager2 = render_endpoint().ok()?.Activate(CLSCTX_ALL, None).ok()?;
        manager.GetSessionEnumerator().ok()?
    };
    let playing = unsafe {
        (0..sessions.GetCount().ok()?).filter_map(|i| sessions.GetSession(i).ok()).any(|session| {
            session.GetState().is_ok_and(|state| state == AudioSessionStateActive)
                && session.cast::<IAudioSessionControl2>().and_then(|s| s.GetProcessId()).ok()
                    .and_then(super::apps::process_exe).as_deref().is_some_and(is_spotify)
        })
    };
    let track = super::apps::windows().into_iter().find_map(|(h, caption)| {
        let (artist, title) = spotify_track(&caption)?;
        super::apps::window_exe(h).as_deref().is_some_and(is_spotify)
            .then(|| Media { title: title.into(), artist: artist.into(), playing, ..Default::default() })
    });
    track.or_else(|| playing.then(|| Media { title: "Spotify".into(), playing: true, ..Default::default() }))
}

fn spotify_track(caption: &str) -> Option<(&str, &str)> {
    let (artist, title) = caption.split_once(" - ")?;
    let (artist, title) = (artist.trim(), title.trim());
    (!artist.is_empty() && !title.is_empty()).then_some((artist, title))
}

#[cfg(test)]
#[test]
fn spotify_caption_keeps_the_complete_track_name() {
    assert_eq!(spotify_track("Artist - Track - Live"), Some(("Artist", "Track - Live")));
    assert_eq!(spotify_track("Spotify Premium"), None);
    assert_eq!(spotify_track("Artist - "), None);
}

/// Kapağı ortadan kare keserek 144×144 BGRA'ya çevirir.
fn cover(r: &Result<windows::Storage::Streams::IRandomAccessStreamReference>) -> Result<(u32, u32, Vec<u8>)> {
    let s = r.as_ref().map_err(|e| e.clone())?.OpenReadAsync()?.join()?;
    let size = s.Size()?.min(16 << 20) as u32;
    let reader = DataReader::CreateDataReader(&s)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0u8; reader.UnconsumedBufferLength()? as usize];
    reader.ReadBytes(&mut bytes)?;
    decode(&bytes, 144, 144)
}

/// Resim dosyasının baytlarını ortadan, oranı koruyarak keser; w×h BGRA'ya (önceden çarpılmış) çevirir.
pub fn decode(bytes: &[u8], w: u32, h: u32) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let mem = SHCreateMemStream(Some(bytes)).ok_or_else(windows::core::Error::from_thread)?;
        let frame = f.CreateDecoderFromStream(&mem, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let k = (iw as f64 / w as f64).min(ih as f64 / h as f64);
        let (cw, ch) = (((w as f64 * k) as u32).clamp(1, iw.max(1)), ((h as f64 * k) as u32).clamp(1, ih.max(1)));
        let clip = f.CreateBitmapClipper()?;
        clip.Initialize(&frame, &WICRect { X: ((iw - cw) / 2) as i32, Y: ((ih - ch) / 2) as i32, Width: cw as i32, Height: ch as i32 })?;
        let scale = f.CreateBitmapScaler()?;
        scale.Initialize(&clip, w, h, WICBitmapInterpolationModeFant)?;
        let conv = f.CreateFormatConverter()?;
        conv.Initialize(&scale, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok((w, h, px))
    }
}

// ---------------------------------------------------------------------------

fn render_endpoint() -> Result<IMMDevice> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

fn endpoint() -> Result<IAudioEndpointVolume> {
    unsafe { render_endpoint()?.Activate(CLSCTX_ALL, None) }
}
/// Varsayılan çıkışın (düzey 0–1, sessiz mi) durumu; ses aygıtı yoksa None.
pub fn volume() -> Option<(f32, bool)> {
    let v = endpoint().ok()?;
    unsafe { Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())) }
}

pub fn set_volume(level: f32) {
    let _ = endpoint().and_then(|v| unsafe {
        v.SetMute(false, std::ptr::null())?;
        v.SetMasterVolumeLevelScalar(level, std::ptr::null())
    });
}

pub fn change_volume(delta: f32) {
    let _ = endpoint().and_then(|v| unsafe {
        v.SetMute(false, std::ptr::null())?;
        v.SetMasterVolumeLevelScalar((v.GetMasterVolumeLevelScalar()? + delta).clamp(0.0, 1.0), std::ptr::null())
    });
}

pub fn toggle_mute() {
    let _ = endpoint().and_then(|v| unsafe { v.SetMute(!v.GetMute()?.as_bool(), std::ptr::null()) });
}

// ---------------------------------------------------------------------------

fn ticks(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

/// İki çağrı arasındaki toplam CPU kullanımı (0–1).
#[derive(Default)]
pub struct Cpu(u64, u64);

impl Cpu {
    pub fn sample(&mut self) -> f32 {
        let (mut i, mut k, mut u) = Default::default();
        if unsafe { GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)) }.is_err() {
            return 0.0;
        }
        // Çekirdek süresi boşta geçeni de içerir.
        let (idle, all) = (ticks(i), ticks(k) + ticks(u));
        let (di, da) = (idle - self.0, all - self.1);
        let first = self.1 == 0;
        (self.0, self.1) = (idle, all);
        if first || da == 0 { 0.0 } else { 1.0 - di as f32 / da as f32 }
    }
}

/// Windows sürücüsünün (toplam, boş) baytı.
pub fn system_disk() -> (u64, u64) {
    let root = wide(format!("{}\\", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())));
    let (mut free, mut total) = (0u64, 0u64);
    let _ = unsafe { GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), Some(&mut free), Some(&mut total), None) };
    (total, free)
}

// ---------------------------------------------------------------------------

const KEY: &str = r"Software\RustFare\Shell";

pub fn reg_get(name: &str) -> Option<u32> {
    let (k, n) = (wide(KEY), wide(name));
    let (mut v, mut len) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut len)) }.ok().ok()?;
    Some(v)
}

/// Kabuk kapanınca Windows onu yeniden açar mı (varsayılan evet)?
pub fn auto_restart_shell() -> bool {
    let (mut v, mut len) = (1u32, 4u32);
    let _ = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"), w!("AutoRestartShell"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut len)) };
    v != 0
}

pub fn reg_set(name: &str, v: Option<u32>) {
    let (k, n) = (wide(KEY), wide(name));
    let (k, n) = (PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()));
    let _ = unsafe {
        match v {
            Some(v) => RegSetKeyValueW(HKEY_CURRENT_USER, k, n, REG_DWORD.0, Some(&v as *const _ as *const _), 4),
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, k, n),
        }
    };
}

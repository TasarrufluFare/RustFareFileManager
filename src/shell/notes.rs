//! Windows bildirimleri ve kablosuz bağlantılar (Wi-Fi, Bluetooth): arka planda okunur, komutla değiştirilir.

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::core::Result;
use windows::Networking::Connectivity::NetworkInformation;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Note {
    pub id: u32,
    pub app: String,
    /// `shell:AppsFolder\…`; bilinmiyorsa boş
    pub target: String,
    pub title: String,
    pub body: String,
    /// Unix saniyesi
    pub time: i64,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Net {
    #[default]
    Off,
    Ethernet,
    Wifi,
}

impl Net {
    pub fn icon(self) -> char {
        match self {
            Net::Off => '\u{F384}',
            Net::Ethernet => '\u{E839}',
            Net::Wifi => '\u{E701}',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Net::Off => "Bağlantı yok",
            Net::Ethernet => "Ethernet",
            Net::Wifi => "Wi-Fi",
        }
    }

    /// Bağlantı yoksa Windows profil döndürmez.
    fn read() -> Self {
        let kind = NetworkInformation::GetInternetConnectionProfile().and_then(|p| p.NetworkAdapter()).and_then(|a| a.IanaInterfaceType());
        match kind {
            Err(_) => Net::Off,
            Ok(71) => Net::Wifi, // IEEE 802.11
            Ok(_) => Net::Ethernet,
        }
    }
}

#[derive(Clone, PartialEq, Default)]
pub struct State {
    /// İnternet bağlantısı
    pub net: Net,
    /// En yenisi başta
    pub notes: Vec<Note>,
    /// Windows bildirim okumaya izin vermiyor
    pub denied: bool,
    /// (Bluetooth mu, açık mı)
    pub radios: Vec<(bool, bool)>,
}

pub enum Cmd {
    Refresh,
    Remove(u32),
    /// Panelde görünen bildirimler
    Clear(Vec<u32>),
    Radio(usize),
}

pub struct Watch {
    pub now: Arc<Mutex<State>>,
    tx: Sender<Cmd>,
}

impl Watch {
    pub fn start(notify: HWND, msg: u32) -> Self {
        let now = Arc::new(Mutex::new(State::default()));
        let (tx, rx) = channel();
        let (out, h) = (now.clone(), notify.0 as isize);
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let listener = UserNotificationListener::Current();
            if let Ok(l) = &listener {
                let _ = l.RequestAccessAsync().and_then(|o| o.join());
            }
            let _ = Radio::RequestAccessAsync().and_then(|o| o.join());
            loop {
                let radios = radios().unwrap_or_default();
                let mut s = State { net: Net::read(), radios: radios.iter().map(|(_, b, on)| (*b, *on)).collect(), ..Default::default() };
                match listener.as_ref().map_err(|e| e.clone()).and_then(read) {
                    Ok(n) => s.notes = n,
                    Err(_) => s.denied = true,
                }
                if *out.lock().unwrap() != s {
                    *out.lock().unwrap() = s;
                    let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0)) };
                }
                // Paketsiz programlara değişiklik olayı gelmiyor: seyrek yokla.
                let cmd = match rx.recv_timeout(Duration::from_secs(5)) {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                let remove = |ids: &[u32]| {
                    if let Ok(l) = &listener {
                        ids.iter().for_each(|i| drop(l.RemoveNotification(*i)));
                    }
                };
                match cmd {
                    Cmd::Refresh => {}
                    Cmd::Remove(id) => remove(&[id]),
                    Cmd::Clear(ids) => remove(&ids),
                    Cmd::Radio(i) => {
                        if let Some((r, _, on)) = radios.get(i) {
                            let _ = r.SetStateAsync(if *on { RadioState::Off } else { RadioState::On }).and_then(|o| o.join());
                        }
                    }
                }
            }
        });
        Self { now, tx }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

fn radios() -> Result<Vec<(Radio, bool, bool)>> {
    let mut v = Vec::new();
    for r in Radio::GetRadiosAsync()?.join()? {
        let k = r.Kind()?;
        if k == RadioKind::WiFi || k == RadioKind::Bluetooth {
            let on = r.State()? == RadioState::On;
            v.push((r, k == RadioKind::Bluetooth, on));
        }
    }
    Ok(v)
}

fn read(l: &UserNotificationListener) -> Result<Vec<Note>> {
    if l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return Err(windows::Win32::Foundation::E_ACCESSDENIED.into());
    }
    let mut v: Vec<Note> = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?.into_iter().filter_map(|n| note(&n).ok()).collect();
    v.sort_by_key(|n| std::cmp::Reverse(n.time));
    Ok(v)
}

fn note(n: &UserNotification) -> Result<Note> {
    let mut out = Note { id: n.Id()?, time: n.CreationTime()?.UniversalTime / 10_000_000 - 11_644_473_600, ..Default::default() };
    // Bazı masaüstü programlarında uygulama bilgisi yoktur; bildirim yine gösterilir.
    if let Ok(a) = n.AppInfo() {
        out.app = a.DisplayInfo().and_then(|d| d.DisplayName()).map(|s| s.to_string()).unwrap_or_default();
        out.target = a.AppUserModelId().map(|s| format!("{}{s}", super::apps::APPS_FOLDER)).unwrap_or_default();
    }
    let texts = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()?;
    let mut t = texts.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string()).filter(|t| !t.trim().is_empty());
    out.title = t.next().unwrap_or_default();
    out.body = t.collect::<Vec<_>>().join("\n");
    Ok(out)
}

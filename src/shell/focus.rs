//! Çubuktan istenen pencereyi öne getirme ve küçültme.
//!
//! Windows'a verilen istekler hemen yerine gelmez: meşgul program onları geç işler, Windows odağı vermeyi reddedebilir. Bu
//! yüzden son istek (`Goal`) saklanır; bir iş parçacığı sonuç gerçekleşene kadar denetler ve eksik kalanı yineler (`Plan`).
//! İstek sonuçlanmadan yapılan tıklama, pencerenin o anki durumuna değil isteğe göre yorumlanır (`pending`).

use std::ffi::c_void;
use std::sync::atomic::Ordering as AO;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{apps, DESK};
use crate::platform::win;

#[derive(Clone, Copy)]
struct Goal {
    id: u32,
    h: isize,
    up: bool,
    at: Option<Instant>,
}

/// `at` yoksa bekleyen istek yok.
static GOAL: Mutex<Goal> = Mutex::new(Goal { id: 0, h: 0, up: false, at: None });

const LIMIT: Duration = Duration::from_secs(3);

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut c_void)
}

fn small(h: HWND) -> bool {
    unsafe { IsIconic(h) }.as_bool()
}

fn set(h: HWND, up: bool, at: Option<Instant>) -> u32 {
    let mut g = GOAL.lock().unwrap();
    *g = Goal { id: g.id.wrapping_add(1), h: h.0 as isize, up, at };
    g.id
}

/// Son isteğin numarası; değiştiyse araya yeni bir istek girmiştir.
pub fn current() -> u32 {
    GOAL.lock().unwrap().id
}

/// Bekleyen isteği bırakır: açılan panelin ya da menünün odağını geri almasın.
pub fn cancel() {
    set(HWND::default(), false, None);
}

/// Daha gerçekleşmemiş istek: pencere ve açılacak mı (true) küçülecek mi (false).
pub fn pending() -> Option<(HWND, bool)> {
    let g = *GOAL.lock().unwrap();
    let h = hwnd(g.h);
    (g.at?.elapsed() < LIMIT && (g.up || !small(h))).then_some((h, g.up))
}

pub fn minimize(h: HWND) {
    set(h, false, Some(Instant::now()));
    let _ = unsafe { ShowWindowAsync(h, SW_MINIMIZE) };
}

/// Küçültülmüş pencereyi eski hâliyle açar. SW_RESTORE'un ikincisi ekranı kaplayan pencereyi ufaltırdı; bu yinelenebilir.
pub fn open(h: HWND) {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let _ = unsafe { GetWindowPlacement(h, &mut p) };
    let max = if small(h) { p.flags.contains(WPF_RESTORETOMAXIMIZED) } else { p.showCmd == SW_SHOWMAXIMIZED.0 as u32 };
    let _ = unsafe { ShowWindowAsync(h, if max { SW_SHOWMAXIMIZED } else { SW_RESTORE }) };
}

fn place(h: HWND, after: HWND) {
    let _ = unsafe { SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
}

/// Odağı alacak pencere: açık bir iletişim kutusu varsa asıl pencere devre dışıdır, kutu öne gelmelidir.
fn focusable(h: HWND) -> HWND {
    let p = unsafe { GetLastActivePopup(h) };
    if !p.is_invalid() && unsafe { IsWindowVisible(p) }.as_bool() { p } else { h }
}

/// Öndeki pencere `h` ya da ona ait bir iletişim kutusu mu?
fn in_front(h: HWND) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    fg == h || (!fg.is_invalid() && unsafe { GetAncestor(fg, GA_ROOTOWNER) } == h)
}

/// `force`: Windows odağı vermedi. Ana uygulamanın yöntemi denenir; pencere yine arkadaysa bir an "hep üstte" yapılır, bu
/// odak izni istemez. Programın bunu işlemesi beklenir (yalnızca iş parçacığında çağrılır): sırada biriken istekler geç işlenip
/// pencereyi yeniden arkaya atardı.
fn lift(h: HWND, force: bool) {
    let w = focusable(h);
    if !force {
        let _ = unsafe { SetForegroundWindow(w) };
        place(h, HWND_TOP);
        return;
    }
    win::bring_to_front(w.0 as isize);
    let topmost = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    if !topmost && !apps::on_top(h) {
        place(h, HWND_TOPMOST);
        place(h, HWND_NOTOPMOST);
        let t = Instant::now();
        while !apps::on_top(h) && t.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Pencereyi açar, öne ve en üste getirir.
pub fn show(h: HWND, thumbnail_host: Option<HWND>) {
    // Küçülme isteği daha işlenmediyse pencere hâlâ açık görünür: birazdan küçülecek.
    let late = pending() == Some((h, false));
    let id = set(h, true, Some(Instant::now()));
    let closed = small(h);
    if late || closed {
        open(h);
    }
    lift(h, false);
    let h = h.0 as isize;
    let thumbnail_host = thumbnail_host.map(|host| host.0 as isize);
    std::thread::spawn(move || {
        let (h, start) = (hwnd(h), Instant::now());
        let mut plan = Plan { late, closed, ..Default::default() };
        let mut restore_requested = late || closed;
        let mut ok = false;
        while start.elapsed() < LIMIT {
            std::thread::sleep(Duration::from_millis(40));
            if current() != id || !unsafe { IsWindow(Some(h)) }.as_bool() {
                return;
            }
            match plan.next(start.elapsed().as_millis() as u32, small(h), in_front(h), apps::on_top(h)) {
                Step::Wait => {}
                Step::Open => {
                    restore_requested = true;
                    open(h);
                }
                Step::Lift(force) => lift(h, force),
                Step::Done(good) => {
                    ok = good;
                    break;
                }
            }
        }
        if !ok {
            log(h, plan.tries);
        }
        {
            let mut g = GOAL.lock().unwrap();
            if g.id != id {
                return;
            }
            g.at = None;
        }
        if ok && restore_requested && !small(h) {
            if let Some(host) = thumbnail_host {
                super::preview::refresh_source(hwnd(host), h);
            }
        }
    });
}

#[derive(Debug, PartialEq)]
enum Step {
    Wait,
    Open,
    Lift(bool),
    /// İstek gerçekleşti (true) ya da bırakıldı.
    Done(bool),
}

/// Pencerenin görülen durumuna göre sıradaki adım; zamanlar istekten bu yana milisaniye.
#[derive(Default)]
struct Plan {
    /// Daha önce istenen küçülme her an gelebilir.
    late: bool,
    /// Son bakışta küçüktü.
    closed: bool,
    good: u32,
    tries: u32,
    opened: u32,
    lifted: u32,
}

impl Plan {
    fn next(&mut self, t: u32, small: bool, front: bool, top: bool) -> Step {
        if small {
            // Yeni küçüldüyse beklemeden aç; sonra seyrek yinele.
            let now = !std::mem::replace(&mut self.closed, true) || t >= self.opened + 300;
            (self.late, self.good) = (false, 0);
            if now {
                self.opened = t;
                return Step::Open;
            }
            return Step::Wait;
        }
        self.closed = false;
        self.late &= t < 1500;
        if front && top {
            self.good += 1;
            return if self.good > 1 && !self.late { Step::Done(true) } else { Step::Wait };
        }
        // Bir kez öne geldi, sonra başka pencere öne geçti: kullanıcı ona geçmiştir.
        if self.good > 0 && !front && !self.late {
            return Step::Done(true);
        }
        if self.late {
            return Step::Wait;
        }
        // En üstte ama odak verilmiyor: zorlamak yalnızca titretir. Geç işlenen bir istek onu indirebilir, biraz izle.
        if top && self.tries > 1 {
            return if t < self.lifted + 600 { Step::Wait } else { Step::Done(false) };
        }
        if self.tries == 5 {
            return Step::Done(false);
        }
        if t < self.lifted + (50 << self.tries) {
            return Step::Wait;
        }
        (self.tries, self.lifted) = (self.tries + 1, t);
        Step::Lift(self.tries > 1)
    }
}

/// Öne gelmeyen pencereler: `%LOCALAPPDATA%\RustFare\one-getirme.log`. Yalnızca program adları ve durum yazılır, başlık yazılmaz.
fn log(h: HWND, tries: u32) {
    use std::io::Write;
    let fg = unsafe { GetForegroundWindow() };
    let desk = fg.0 as isize == DESK.load(AO::Relaxed);
    let line = format!(
        "{} istenen={} küçük={} önde={} üstte={} deneme={tries} öndeki={}\n",
        chrono::Local::now().format("%d.%m %H:%M:%S"),
        apps::program(h),
        small(h),
        in_front(h),
        apps::on_top(h),
        if desk { "masaüstü".into() } else { apps::program(fg) },
    );
    let path = apps::pins_file().with_file_name("one-getirme.log");
    let big = std::fs::metadata(&path).is_ok_and(|m| m.len() > 64 * 1024);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Adımları 40 ms arayla yürütür; `see` o andaki durumu (küçük, önde, üstte) verir.
    fn run(late: bool, mut see: impl FnMut(u32, &[Step]) -> (bool, bool, bool)) -> Vec<Step> {
        let mut p = Plan { late, ..Default::default() };
        let mut out: Vec<Step> = Vec::new();
        for t in (40..3000).step_by(40) {
            let (s, f, u) = see(t, &out);
            match p.next(t, s, f, u) {
                Step::Wait => {}
                x => out.push(x),
            }
            if matches!(out.last(), Some(Step::Done(_))) {
                break;
            }
        }
        out
    }

    #[test]
    fn a_normal_switch_needs_nothing_more() {
        assert_eq!(run(false, |_, _| (false, true, true)), [Step::Done(true)]);
    }

    #[test]
    fn a_late_minimize_is_undone() {
        // Pencere önde görünür, 400 ms sonra eski istek yüzünden küçülür.
        let r = run(true, |t, done| {
            let opened = done.contains(&Step::Open);
            (t >= 400 && !opened, !opened || done.iter().any(|s| matches!(s, Step::Lift(_))), true)
        });
        assert_eq!(r, [Step::Open, Step::Lift(false), Step::Done(true)]);
    }

    #[test]
    fn waiting_for_a_late_minimize_costs_no_try() {
        // Odak verilmiyor; küçülme 400 ms sonra gelir, zorlanınca en üste çıkar ama bir kez geri düşer.
        let r = run(true, |t, done| {
            let forced = done.iter().filter(|s| **s == Step::Lift(true)).count();
            (t >= 400 && !done.contains(&Step::Open), false, t < 400 || (forced == 1 && t < 800) || forced > 1)
        });
        assert_eq!(r, [Step::Open, Step::Lift(false), Step::Lift(true), Step::Lift(true), Step::Done(false)]);
    }

    #[test]
    fn a_busy_window_is_opened_again() {
        let r = run(false, |t, _| (t < 700, true, true));
        assert_eq!(r, [Step::Open, Step::Open, Step::Open, Step::Done(true)]);
    }

    #[test]
    fn a_refused_window_is_forced_then_given_up() {
        assert_eq!(run(false, |_, _| (false, false, false)), [Step::Lift(false), Step::Lift(true), Step::Lift(true), Step::Lift(true), Step::Lift(true), Step::Done(false)]);
    }

    #[test]
    fn a_visible_window_without_focus_is_left_alone() {
        let r = run(false, |_, done| (false, false, done.contains(&Step::Lift(true))));
        assert_eq!(r, [Step::Lift(false), Step::Lift(true), Step::Done(false)]);
    }

    #[test]
    fn leaving_for_another_window_is_respected() {
        assert_eq!(run(false, |t, _| (false, t < 60, t < 60)), [Step::Done(true)]);
    }
}

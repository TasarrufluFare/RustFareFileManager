//! Görev çubuğunun kendisi: yerleşim, çizim ve tıklamalar. Pencere iletileri `shell::mod`'da karşılanır.

use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, RECT};

use super::apps::{App, Apps, Ident};
use super::floating::{self, Drag, Handle, Placement};
use super::gfx::{ease, rgb, Align, Canvas, Color, Rect, Spring, View};
use super::notes::Net;
use super::sys::Media;
use super::{Act, Style};

/// Çubuğun yüksekliği (96 DPI).
pub const HEIGHT: f32 = 48.0;
/// Yüzen çubuğun ekran kenarlarına ve pencerelere uzaklığı.
pub const GAP: f32 = 6.0;
const ICON: f32 = 28.0;
const MIN_APP_STEP: f32 = 34.0;
/// Üzerine gelinen simgenin büyümesi. Dikey çubukta yandaki gösterge çizgisine değmesin diye daha azdır.
const ZOOM: f32 = 0.28;
const ZOOM_VERTICAL: f32 = 0.18;

/// Bir düğmenin hareketi: büyüme (0–1) ve basıklık (+ yassı, − uzamış).
#[derive(Clone, Copy, Default)]
struct Motion {
    zoom: Spring,
    squash: Spring,
    moving: bool,
}

impl Motion {
    /// Genişlik ve yükseklik çarpanları.
    fn scale(&self, zoom: f32) -> (f32, f32) {
        let (z, q) = (1.0 + zoom * self.zoom.v, self.squash.v.clamp(-1.0, 1.3));
        (z * (1.0 + 0.10 * q), z * (1.0 - 0.14 * q))
    }
}

/// Tıklanan uygulamanın simgesine verilen dürtme.
#[derive(Clone, Copy, PartialEq)]
pub enum Nudge {
    /// Pencere çubuğa iner: simge yutar gibi yassılır.
    Swallow,
    /// Pencere açılır: simge yukarı uzar.
    Rise,
}

/// Fare `hot` uygulamasındayken `i` ne kadar büyür: komşular hafifçe eşlik eder.
fn zoom_target(hot: Option<Hit>, hit: Hit) -> f32 {
    match (hot, hit) {
        (Some(a), b) if a == b => 1.0,
        (Some(Hit::App(a)), Hit::App(b)) if a.abs_diff(b) == 1 => 0.3,
        _ => 0.0,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hit {
    Start,
    Search,
    App(usize),
    MoreApps,
    Media,
    Tray,
    Network,
    Volume,
    Clock,
    Desktop,
}

pub struct Bar {
    pub hwnd: HWND,
    pub canvas: Canvas,
    pub apps: Apps,
    pub hot: Option<Hit>,
    pub down: Option<Hit>,
    /// Basılan uygulama ve basılan yer: bırakılana kadar düğmelerin sırası değişebilir.
    key: Option<Ident>,
    at: f32,
    pub active: HWND,
    pub volume: Option<(f32, bool)>,
    pub clock: (String, String),
    /// Panel açılmadan gelen yeni bildirim var
    pub unread: bool,
    pub net: Net,
    /// Kenarlardan ayrık, yuvarlak köşeli
    pub placement: Placement,
    pub layout_locked: bool,
    pub drag: Option<Drag>,
    items: Vec<(Hit, Rect)>,
    glow: HashMap<Hit, f32>,
    motion: HashMap<Hit, Motion>,
    page: usize,
    pages: usize,
    wheel_delta: i32,
}

/// Kabuktan istenecek simge boyutu. Küçük boyutları kabuk kaba küçültür; 48 ve 256 simge dosyalarında hazır bulunur.
/// (256'yı hep istemek olmaz: bu boyutu olmayan simgeler büyük bir çerçevenin ortasında minicik gelir.)
pub fn icon_source(px: f32) -> i32 {
    if px <= 48.0 { 48 } else { 256 }
}

/// Birimlerin yatay başlangıçları: ortalanmış grup, sol/sağ bölümlere taşmaz.
pub fn center_start(total: f32, group: f32, left: f32, right: f32) -> f32 {
    ((total - group) / 2.0).min(right - group).max(left)
}

/// Düğme, sağındaki 2 birimlik boşluğu da kapsar: aralarda ölü yer kalmaz.
fn spans(r: &Rect, x: f32) -> bool {
    x >= r.x && x < r.x + r.w + r.w.min(2.0)
}

fn axis_rect(r: Rect, vertical: bool) -> Rect {
    if vertical { Rect::new(r.y, r.x, r.h, r.w) } else { r }
}

/// Simgenin o anki yeri. Yatay çubukta tabanı yerinde durur, yukarı doğru büyür; yeni simge alttan yükselerek belirir.
/// Üst sınır çubuğun kenarında kesilmesini önler.
fn icon_rect(rest: Rect, (sx, sy): (f32, f32), grow: f32, vertical: bool) -> Rect {
    let k = 0.4 + 0.6 * grow;
    let (w, h) = (rest.w * sx * k, rest.h * sy * k);
    if vertical {
        return rest.center(w, h);
    }
    let bottom = rest.y + rest.h;
    let h = h.min(bottom - 1.0);
    Rect::new(rest.x + (rest.w - w) / 2.0, bottom - h + (1.0 - grow) * 8.0, w, h)
}

fn app_page(room: f32, count: usize) -> (usize, usize) {
    let slots = ((room / MIN_APP_STEP) as usize).max(1);
    if count <= slots {
        return (slots, 1);
    }
    let per_page = slots.saturating_sub(1).max(1);
    (per_page, count.div_ceil(per_page))
}

impl Bar {
    pub fn new(hwnd: HWND, canvas: Canvas, icon_px: i32, placement: Placement) -> Self {
        Self {
            hwnd,
            canvas,
            apps: Apps::load(icon_px),
            hot: None,
            down: None,
            key: None,
            at: 0.0,
            active: HWND::default(),
            volume: super::sys::volume(),
            clock: clock(),
            unread: false,
            net: Net::default(),
            placement,
            layout_locked: floating::locked(),
            drag: None,
            items: Vec::new(),
            glow: HashMap::new(),
            motion: HashMap::new(),
            page: 0,
            pages: 1,
            wheel_delta: 0,
        }
    }

    pub fn icon_px(scale: f32) -> i32 {
        icon_source(ICON * scale)
    }

    /// Düğmeler çubuğun bütün yüksekliğinde tıklanır: fare ekranın en alt kenarına dayanınca da.
    pub fn hit(&self, p: (f32, f32)) -> Option<Hit> {
        if self.float_handle(p).is_some() {
            return None;
        }
        let (w, h) = self.canvas.size();
        if !(0.0..w).contains(&p.0) || !(0.0..h).contains(&p.1) {
            return None;
        }
        self.items.iter().find(|(_, r)| spans(&axis_rect(*r, self.placement.vertical()), self.along(p))).map(|(h, _)| *h)
    }

    pub fn float_handle(&self, p: (f32, f32)) -> Option<Handle> {
        floating::handle(p, self.canvas.size(), self.layout_locked)
    }

    fn along(&self, p: (f32, f32)) -> f32 {
        if self.placement.vertical() { p.1 } else { p.0 }
    }

    pub fn press(&mut self, p: (f32, f32)) {
        self.down = self.hit(p);
        self.key = self.app(self.down).map(|a| a.id.clone());
        self.at = self.along(p);
    }

    /// Basılan düğmenin üstünde bırakıldıysa o düğme. Bu arada liste değiştiyse uygulama kimliğinden bulunur; fare
    /// yerinde durup düğme altından kaydıysa da sayılır.
    pub fn release(&mut self, p: (f32, f32)) -> Option<Hit> {
        let (down, key) = (self.down.take()?, self.key.take());
        let down = match (down, key) {
            (Hit::App(i), Some(k)) if self.apps.list.get(i).is_none_or(|a| a.id != k) => Hit::App(self.apps.list.iter().position(|a| a.id == k)?),
            (d, _) => d,
        };
        (self.hit(p) == Some(down) || (self.along(p) - self.at).abs() < 8.0).then_some(down)
    }

    pub fn rect_of(&self, h: Hit) -> Option<Rect> {
        self.items.iter().find(|(x, _)| *x == h).map(|(_, r)| *r)
    }

    /// Pencerenin çubuktaki düğmesi (ekran pikseli); düğmesi bu sayfada değilse çubuğun ortası. Çubukta yoksa `None`.
    pub fn place_of(&self, w: HWND) -> Option<RECT> {
        let i = self.apps.list.iter().position(|a| a.wins.iter().any(|x| x.hwnd == w))?;
        let b = floating::bounds(self.hwnd)?;
        let k = super::scale(self.hwnd);
        let (cw, ch) = ((b.right - b.left) as f32 / k, (b.bottom - b.top) as f32 / k);
        let r = self.rect_of(Hit::App(i)).unwrap_or(Rect::new(0.0, 0.0, cw, ch).center(ICON, ICON));
        let px = |v: f32| (v * k).round() as i32;
        Some(RECT { left: b.left + px(r.x), top: b.top + px(r.y), right: b.left + px(r.x + r.w), bottom: b.top + px(r.y + r.h) })
    }

    pub fn app(&self, h: Option<Hit>) -> Option<&App> {
        match h {
            Some(Hit::App(i)) => self.apps.list.get(i),
            _ => None,
        }
    }

    fn set_page(&mut self, page: usize) -> bool {
        if self.page == page {
            return false;
        }
        self.page = page;
        self.down = None;
        self.hot = None;
        self.key = None;
        self.glow.retain(|hit, _| !matches!(hit, Hit::App(_)));
        self.motion.retain(|hit, _| !matches!(hit, Hit::App(_)));
        for app in &mut self.apps.list {
            app.x = None;
        }
        true
    }

    pub fn nudge(&mut self, hit: Hit, n: Nudge) {
        self.motion.entry(hit).or_default().squash.kick(if n == Nudge::Swallow { 20.0 } else { -20.0 });
    }

    pub fn next_page(&mut self) {
        self.set_page((self.page + 1) % self.pages);
    }

    pub fn wheel_apps(&mut self, hit: Option<Hit>, delta: i16) -> bool {
        if self.pages == 1 || !matches!(hit, Some(Hit::App(_) | Hit::MoreApps)) {
            return false;
        }
        self.wheel_delta += i32::from(delta);
        let notches = self.wheel_delta / 120;
        self.wheel_delta %= 120;
        self.set_page(self.page.saturating_add_signed(-notches as isize).min(self.pages - 1))
    }

    /// Bir kare çizer; animasyon sürüyorsa true.
    pub fn paint(&mut self, st: &Style, media: Option<&Media>, dt: f32) -> bool {
        let (width, height) = self.canvas.size();
        let vertical = self.placement.vertical();
        let (w, h) = if vertical { (height, width) } else { (width, height) };
        let mut items = std::mem::take(&mut self.items);
        items.clear();

        // Sağ: bildirim simgeleri, ses, saat, masaüstü
        // Yüzen çubukta uçlar yuvarlak: içerik biraz içeri çekilir.
        let edge = floating::CORNER;
        let grip = if self.layout_locked || vertical { 0.0 } else { floating::GRIP };
        let top = grip + (h - grip - HEIGHT).max(0.0) / 2.0;
        let body = (h - top).min(HEIGHT);
        let body_rect = |x, width, pad| Rect::new(x, top + pad, width, body - 2.0 * pad);
        let mut x = w - 8.0 - edge;
        items.push((Hit::Desktop, body_rect(x, 8.0, 0.0)));
        let compact = vertical || w < 520.0;
        let utility = if w < 420.0 { 28.0 } else { 32.0 };
        for (hit, bw) in [
            (Hit::Clock, if vertical { 42.0 } else if compact { 62.0 } else { 88.0 }),
            (Hit::Volume, if compact { utility } else { 68.0 }),
            (Hit::Media, utility), (Hit::Network, utility), (Hit::Tray, utility),
        ] {
            if hit == Hit::Volume && self.volume.is_none() {
                continue;
            }
            x -= bw + 2.0;
            items.push((hit, body_rect(x, bw, 4.0)));
        }
        let right = x - 12.0;

        let left = 12.0 + edge;

        // Orta: Başlat, arama ve uygulamalar. Dar çubukta uygulamalar sayfalanır.
        let room = (right - left).max(0.0);
        let system_step = (room / 4.0).min(40.0);
        let app_room = room - 2.0 * system_step;
        let (per_page, pages) = app_page(app_room, self.apps.list.len());
        self.pages = pages;
        self.set_page(self.page.min(pages - 1));
        let first = self.page * per_page;
        let end = (first + per_page).min(self.apps.list.len());
        let count = if pages > 1 { per_page + 1 } else { end - first };
        let step = (app_room / count.max(1) as f32).min(46.0);
        let group = count as f32 * step + 2.0 * system_step;
        let start = if vertical { left } else { center_start(w, group, left, right) };
        let slot = |x: f32, step: f32| body_rect(x, (step - 2.0).max(step / 2.0), 4.0);
        items.push((Hit::Start, slot(start, system_step)));
        items.push((Hit::Search, slot(start + system_step, system_step)));

        let mut busy = false;
        let app_start = start + 2.0 * system_step;
        let app_end = app_start + (count - usize::from(pages > 1)) as f32 * step;
        for (i, a) in self.apps.list.iter_mut().enumerate().skip(first).take(end - first) {
            let r = slot(app_start + (i - first) as f32 * step, step);
            let ax = a.x.get_or_insert(r.x);
            *ax = ax.clamp(app_start, (app_end - step).max(app_start));
            busy |= ease(ax, r.x, dt) | ease(&mut a.grow, 1.0, dt);
            let active = a.wins.iter().any(|w| w.hwnd == self.active);
            let mark = if active { 18.0 } else { a.wins.len().min(2) as f32 * 6.0 };
            busy |= ease(&mut a.mark, mark, dt * 3.0);
            items.push((Hit::App(i), Rect { x: *ax, ..r }));
        }
        if pages > 1 {
            items.push((Hit::MoreApps, slot(app_end, step)));
        }
        for (hit, _) in &items {
            let on = self.hot == Some(*hit);
            let target = if on && self.down == Some(*hit) { 1.5 } else { on as u8 as f32 };
            busy |= ease(self.glow.entry(*hit).or_default(), target, dt);
            let m = self.motion.entry(*hit).or_default();
            let pressed = f32::from(u8::from(on && self.down == Some(*hit)));
            m.moving = m.zoom.step(zoom_target(self.hot, *hit), dt) | m.squash.step(pressed, dt);
            busy |= m.moving;
        }

        if vertical {
            for (_, rect) in &mut items {
                *rect = axis_rect(*rect, true);
            }
        }
        let (glow, motion, apps, active, vol, clock) = (&self.glow, &self.motion, &self.apps.list, self.active, self.volume, &self.clock);
        let (unread, net, locked) = (self.unread, self.net, self.layout_locked);
        let page_label = (pages > 1).then(|| format!("{}/{}", self.page + 1, pages));
        self.canvas.frame(Color::default(), |c| {
            if st.glass.enabled {
                c.glass(Rect::new(0.0, 0.0, width, height), st, st.glass.dock);
            } else {
                c.rect(Rect::new(0.0, 0.0, width, height), 14.0, rgb(st.text, 0.14));
                c.rect(Rect::new(1.0, 1.0, width - 2.0, height - 2.0), 13.0, rgb(st.bg, 1.0));
            }
            if !locked {
                let grip = rgb(st.text, 0.32);
                c.rect(Rect::new(width / 2.0 - 16.0, 4.0, 32.0, 2.0), 1.0, grip);
                for offset in [0.0, 3.0, 6.0] {
                    c.rect(Rect::new(width - 13.0 + offset, height - 7.0 - offset, 2.0, 2.0), 1.0, grip);
                }
            }
            for (hit, r) in &items {
                let g = glow.get(hit).copied().unwrap_or(0.0);
                let app = if let Hit::App(i) = hit { apps.get(*i) } else { None };
                let is_active = app.is_some_and(|a| a.wins.iter().any(|w| w.hwnd == active));
                let flash = app.is_some_and(|a| a.wins.iter().any(|w| w.flash));
                if flash {
                    c.rect(*r, 8.0, rgb(st.accent, 0.35));
                }
                let base = if is_active { 0.10 } else { 0.0 };
                if g > 0.0 || is_active {
                    c.rect(*r, if *hit == Hit::Desktop { 0.0 } else { 8.0 }, rgb(st.text, base + 0.08 * g));
                }
                let (fg, sub) = (rgb(st.text, 1.0), rgb(st.text, 0.65));
                let m = motion.get(hit).copied().unwrap_or_default();
                // Resim ve yazı taşıyanlar kendi içinde hareket eder.
                let still = matches!(hit, Hit::App(_) | Hit::Clock | Hit::Desktop);
                let mid = if *hit == Hit::Volume && !compact { (r.x + 16.0, r.y + r.h / 2.0) } else { (r.x + r.w / 2.0, r.y + r.h / 2.0) };
                let view = View::around(mid, if still { (1.0, 1.0) } else { m.scale(0.14) }, (0.0, 0.0));
                c.viewed(view, || match hit {
                    Hit::Start => {
                        // Dört yapraklı logo; üzerine gelince açılır.
                        let (s, gap) = (8.0, 2.0 + g.min(1.0) * 1.5);
                        let m = r.center(0.0, 0.0);
                        for (dx, dy) in [(-1.0, -1.0), (0.0, -1.0), (-1.0, 0.0), (0.0, 0.0)] {
                            let off = |d: f32| if d < 0.0 { -s - gap / 2.0 } else { gap / 2.0 };
                            c.rect(Rect::new(m.x + off(dx), m.y + off(dy), s, s), 2.0, rgb(st.accent, 1.0));
                        }
                    }
                    Hit::Search => c.glyph('\u{E721}', *r, 17.0, fg),
                    Hit::MoreApps => {
                        let m = r.center(0.0, 0.0);
                        c.glyph('\u{E712}', Rect::new(r.x, m.y - 12.0, r.w, 14.0), 13.0, fg);
                        if let Some(label) = &page_label {
                            c.text(label, Rect::new(r.x, m.y + 2.0, r.w, 12.0), 9.0, false, Align::Center, sub);
                        }
                    }
                    Hit::App(_) => {
                        let a = app.unwrap();
                        let s = ICON.min(r.w).min(r.h);
                        if let Some(img) = &a.icon {
                            let at = Rect { y: r.y - 1.0, ..*r }.center(s, s);
                            let zoom = if vertical { ZOOM_VERTICAL } else { ZOOM };
                            let at = icon_rect(at, m.scale(zoom), a.grow, vertical);
                            if m.moving || a.grow < 1.0 {
                                c.image_moving(img, at, s * (1.0 + zoom), a.grow);
                            } else {
                                c.image(img, at, 0.0, 1.0);
                            }
                        } else if a.loading != Some(true) {
                            c.text(&a.name().chars().take(2).collect::<String>(), *r, 14.0, true, Align::Center, fg);
                        }
                        if a.mark > 0.5 {
                            let col = if is_active { rgb(st.accent, 1.0) } else { rgb(st.text, 0.5) };
                            let mark = a.mark.min(if vertical { r.h } else { r.w });
                            let mark = if vertical {
                                let x = if self.placement == Placement::Left { r.x + r.w - 3.0 } else { r.x };
                                Rect::new(x, r.y + (r.h - mark) / 2.0, 3.0, mark)
                            } else {
                                Rect::new(r.x + (r.w - mark) / 2.0, r.y + r.h - 4.0, mark, 3.0)
                            };
                            c.rect(mark, 1.5, col);
                        }
                    }
                    Hit::Media => c.glyph('\u{E8D6}', *r, 16.0, if media.is_some_and(|m| m.playing) { rgb(st.accent, 1.0) } else { fg }),
                    Hit::Tray => c.glyph('\u{E70E}', *r, 11.0, fg),
                    Hit::Network => c.glyph(net.icon(), *r, 15.0, fg),
                    Hit::Volume => {
                        let (v, mute) = vol.unwrap_or_default();
                        let icon = match (mute, v) {
                            (true, _) => '\u{E74F}',
                            (_, v) if v < 0.34 => '\u{E993}',
                            (_, v) if v < 0.67 => '\u{E994}',
                            _ => '\u{E995}',
                        };
                        c.glyph(icon, if compact { *r } else { Rect { w: 32.0, ..*r } }, 15.0, fg);
                        if !compact {
                            c.text(&format!("%{}", (v * 100.0).round()), Rect::new(r.x + 30.0, r.y, r.w - 34.0, r.h), 12.0, false, Align::Left, if mute { sub } else { fg });
                        }
                    }
                    Hit::Clock => {
                        if vertical {
                            let date = clock.1.get(..5).unwrap_or(&clock.1);
                            c.text(&clock.0, Rect::new(r.x, r.y + 4.0, r.w, 18.0), 12.5, true, Align::Center, fg);
                            c.text(date, Rect::new(r.x, r.y + 22.0, r.w, 15.0), 10.5, false, Align::Center, sub);
                        } else {
                            c.text(&clock.0, Rect::new(r.x, r.y + 2.0, r.w - 8.0, 19.0), 12.5, true, Align::Right, fg);
                            c.text(&clock.1, Rect::new(r.x, r.y + 19.0, r.w - 8.0, 17.0), 11.5, false, Align::Right, sub);
                        }
                        if unread {
                            let dot = if vertical { Rect::new(r.x + r.w - 5.0, r.y + 3.0, 5.0, 5.0) }
                                else { Rect::new(r.x + 5.0, r.y + r.h / 2.0 - 3.0, 6.0, 6.0) };
                            c.rect(dot, 3.0, rgb(st.accent, 1.0));
                        }
                    }
                    Hit::Desktop => {
                        let line = if vertical { r.center((r.w - 24.0).max(0.0), 1.0) } else { r.center(1.0, (r.h - 24.0).max(0.0)) };
                        c.rect(line, 0.0, rgb(st.text, 0.24));
                    }
                });
            }
        });
        self.items = items;
        busy
    }

    /// Sol tık. Arkadaki ya da küçük uygulamanın son kullanılan penceresi öne gelir. Zaten öndeyse: tek pencere küçülür,
    /// birden çoksa seçmek için önizleme açılır (None).
    pub fn click(&self, h: Hit) -> Option<Act> {
        Some(match h {
            Hit::MoreApps => return None,
            Hit::Start => Act::Start,
            Hit::Search => Act::Search,
            Hit::Media => Act::OpenMedia,
            Hit::Tray => Act::Tray,
            Hit::Network => Act::Launch(super::NET_SETTINGS.into()),
            Hit::Volume => Act::Volume,
            Hit::Clock => Act::Center,
            Hit::Desktop => Act::Desktop,
            Hit::App(i) => {
                let a = self.apps.list.get(i)?;
                // `active` geç yenilenebilir: küçük pencere yeniden küçültülmesin.
                let small = |w: &super::apps::Win| unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(w.hwnd) }.as_bool();
                // İsteği daha gerçekleşmemiş pencereye tıklamak onu geri ister: küçülüyorsa açılır, açılıyorsa küçülmez.
                let busy = |w: &super::apps::Win| super::focus::pending().is_some_and(|(h, _)| h == w.hwnd);
                let front = a.wins.iter().any(|w| w.hwnd == self.active && !small(w) && !busy(w) && super::apps::on_top(w.hwnd));
                match a.wins.as_slice() {
                    [] => Act::Launch(a.target()?),
                    [w] if front => Act::Minimize(w.hwnd),
                    [_, ..] if front => return None,
                    [w, ..] => {
                        let last = a.wins.iter().find(|w| w.hwnd == a.last).or_else(|| a.wins.iter().find(|w| !small(w)));
                        Act::Activate(last.unwrap_or(w).hwnd)
                    }
                }
            }
        })
    }
}

pub fn clock() -> (String, String) {
    let n = chrono::Local::now();
    (n.format("%H:%M").to_string(), n.format("%d.%m.%Y").to_string())
}

#[cfg(test)]
mod tests {
    use super::{app_page, center_start, icon_rect, spans, zoom_target, Hit, Motion, Rect, ZOOM, ZOOM_VERTICAL};

    #[test]
    fn a_growing_icon_keeps_its_base_and_stays_inside_the_bar() {
        let rest = Rect::new(10.0, 9.0, 28.0, 28.0);
        let mut m = Motion::default();
        assert_eq!(icon_rect(rest, m.scale(ZOOM), 1.0, false), rest);
        (m.zoom.v, m.squash.v) = (1.1, -1.0);
        let big = icon_rect(rest, m.scale(ZOOM), 1.0, false);
        assert!(big.y >= 0.99 && (big.y + big.h - 37.0).abs() < 1e-3 && big.w > 28.0, "{big:?}");
        (m.zoom.v, m.squash.v) = (0.0, 1.0);
        let flat = icon_rect(rest, m.scale(ZOOM), 1.0, false);
        assert!(flat.w > 28.0 && flat.h < 28.0, "basılınca yassılır");
        (m.zoom.v, m.squash.v) = (1.0, 0.0);
        let side = icon_rect(rest, m.scale(ZOOM_VERTICAL), 1.0, true);
        assert!(side.x + side.w < 41.0, "gösterge çizgisine değmez: {side:?}");
    }

    #[test]
    fn neighbours_follow_the_hovered_icon_a_little() {
        let hot = Some(Hit::App(3));
        assert_eq!([2, 3, 4, 5].map(|i| zoom_target(hot, Hit::App(i))), [0.3, 1.0, 0.3, 0.0]);
        assert_eq!(zoom_target(hot, Hit::Start), 0.0);
        assert_eq!(zoom_target(None, Hit::App(3)), 0.0);
    }

    #[test]
    fn overflow_reserves_a_button_and_keeps_slots_on_the_last_page() {
        assert_eq!(app_page(170.0, 5), (5, 1));
        assert_eq!(app_page(170.0, 6), (4, 2));
        assert_eq!(app_page(170.0, 13), (4, 4));
        assert_eq!(app_page(35.0, 3), (1, 3));
    }

    #[test]
    fn buttons_leave_no_dead_gap() {
        let (a, b) = (Rect::new(100.0, 4.0, 44.0, 40.0), Rect::new(146.0, 4.0, 44.0, 40.0));
        assert!(spans(&a, 100.0) && spans(&a, 145.9) && !spans(&a, 146.0));
        assert!(spans(&b, 146.0) && !spans(&b, 99.0));
    }

    #[test]
    fn apps_stay_centered_until_they_hit_the_sides() {
        assert_eq!(center_start(1920.0, 400.0, 322.0, 1700.0), 760.0);
        assert_eq!(center_start(1920.0, 1370.0, 322.0, 1700.0), 322.0, "sola yaslanır");
        assert_eq!(center_start(1000.0, 500.0, 12.0, 700.0), 200.0, "sağ bölüme taşmaz");
    }
}

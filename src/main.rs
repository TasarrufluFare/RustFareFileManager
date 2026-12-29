#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod gui;
mod platform;
mod shell;

use eframe::egui;
use gui::app;
use platform::{tray, win};

fn load_fonts(ctx: &egui::Context) -> bool {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let fdir = std::path::Path::new(&windir).join("Fonts");

    let mut add = |name: &str, files: &[&str]| -> bool {
        for f in files {
            if let Ok(bytes) = std::fs::read(fdir.join(f)) {
                fonts.font_data.insert(name.to_owned(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    };

    let has_ui = add("segoe", &["segoeui.ttf"]);
    let has_ui_bold = add("segoe-bold", &["segoeuib.ttf", "seguisb.ttf"]);
    let has_sym = add("segoe-symbol", &["seguisym.ttf"]);
    let has_icons = add("icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    let has_mono = add("mono", &["CascadiaMono.ttf", "consola.ttf"]);

    let prop = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    if has_ui {
        prop.insert(0, "segoe".into());
    }
    if has_sym {
        prop.push("segoe-symbol".into());
    }
    if has_mono {
        fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "mono".into());
    }
    // Simge yazı tipi ailesi (yoksa normal yazı tipine düşer).
    let mut icon_family = Vec::new();
    if has_icons {
        icon_family.push("icons".to_string());
    }
    icon_family.extend(fonts.families[&egui::FontFamily::Proportional].iter().cloned());
    fonts.families.insert(egui::FontFamily::Name("icons".into()), icon_family);

    let mut bold = Vec::new();
    if has_ui_bold {
        bold.push("segoe-bold".to_string());
    }
    bold.extend(fonts.families[&egui::FontFamily::Proportional].iter().cloned());
    fonts.families.insert(egui::FontFamily::Name("bold".into()), bold);

    ctx.set_fonts(fonts);
    has_icons
}

/// Pencere / görev çubuğu simgesi (assets/make_icon.ps1 ile üretilir).
fn window_icon() -> egui::IconData {
    egui::IconData { rgba: include_bytes!("../assets/icon_64.rgba").to_vec(), width: 64, height: 64 }
}

fn main() -> eframe::Result<()> {
    win::com_init_sta();
    let first = std::env::args_os().nth(1);

    // Kurulum programının kullandığı komut satırı seçenekleri (arayüz açılmaz).
    if let Some(arg) = first.as_ref().and_then(|a| a.to_str()) {
        let exe = std::env::current_exe().unwrap_or_default();
        match arg {
            "--set-default-file-manager" => {
                let code = match win::set_default_file_manager(win::DEFAULT_FM_BASE, &exe) {
                    Ok(()) => 0,
                    Err(_) => 1,
                };
                std::process::exit(code);
            }
            "--unset-default-file-manager" => {
                win::unset_default_file_manager(win::DEFAULT_FM_BASE);
                std::process::exit(0);
            }
            "--shell" => {
                shell::run(&std::env::args().skip(2).collect::<Vec<_>>());
                std::process::exit(0);
            }
            "--dialog-guard" => {
                let n = |i| std::env::args().nth(i).and_then(|a| a.parse::<isize>().ok());
                if let (Some(pid), Some(dlg)) = (n(2), n(3)) {
                    platform::pick::guard(pid as u32, dlg);
                }
                std::process::exit(0);
            }
            "--open" => {
                std::process::exit(std::env::args_os().nth(2).map_or(1, |p| win::open_here(p.as_ref())));
            }
            "--version" => {
                println!("{}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            _ => {}
        }
    }
    // Komut satırı: [--new-window] [--timing] [yol]
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let new_window = args.iter().any(|a| a == "--new-window");
    // Oturum açılışında arka planda (penceresiz) başlatma: zaten çalışan varsa hiçbir şey yapma.
    if args.iter().any(|a| a == "--background") {
        if !new_window && win::running_instance_exists() {
            return Ok(());
        }
        tray::STARTED_IN_BACKGROUND.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    // "Gezgin Ara" düğmesi: çalışan Gezgin Fare'de arama penceresini aç; çalışan yoksa tepside başla ve aç.
    if args.iter().any(|a| a == "--search") {
        if !new_window && win::forward_to_running(win::SEARCH_REQUEST) {
            return Ok(());
        }
        tray::STARTED_IN_BACKGROUND.store(true, std::sync::atomic::Ordering::SeqCst);
        win::queue_open_request(win::SEARCH_REQUEST);
    }
    if args.iter().any(|a| a == "--timing") {
        // Başlatma süresi ölçümü: %TEMP%\rustfare-timing.log
        std::env::set_var("RUSTFARE_BENCH_LOG", std::env::temp_dir().join("rustfare-timing.log"));
    }
    args.retain(|a| !a.starts_with("--"));
    // Gezgin'in %1 bağımsız değişkeni "C:\" gibi köklerde sondaki tırnağı bozabilir.
    let path_arg = args.first().map(|a| a.trim_end_matches('"').to_string()).filter(|a| !a.is_empty());
    let t0 = std::time::Instant::now();
    if !new_window && win::forward_to_running(path_arg.as_deref().unwrap_or("")) {
        return Ok(());
    }
    let start = path_arg.map(std::path::PathBuf::from);
    win::refresh_search_icon();
    app::STARTUP.get_or_init(|| t0);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gezgin Fare")
            .with_icon(std::sync::Arc::new(window_icon()))
            .with_inner_size([1200.0, 760.0])
            .with_min_inner_size([640.0, 400.0])
            .with_drag_and_drop(true)
            .with_transparent(true)
            // Oturum açılışında arka planda başlarken odağı çalma.
            .with_active(!tray::STARTED_IN_BACKGROUND.load(std::sync::atomic::Ordering::SeqCst)),
        // Pencere yerleşimini (dış çerçeve) uygulama kendisi kaydeder; özel başlık
        // çubuğunda iç alan boyutu kaydedilirse pencere her açılışta büyürdü.
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "RustFare",
        options,
        Box::new(move |cc| {
            let has_icons = load_fonts(&cc.egui_ctx);
            Ok(Box::new(app::App::new(cc, start, has_icons)))
        }),
    )
}

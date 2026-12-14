pub mod app;
pub mod hackrf;
pub mod pluto;
pub mod presets;
pub mod waterfall;

use std::fs;
use std::sync::Arc;

pub use app::SdrSweeperApp;
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily};

pub fn install_korean_fonts(ctx: &egui::Context) {
    let candidates: &[&str] = if cfg!(target_os = "windows") {
        &[
            "C:\\Windows\\Fonts\\malgun.ttf",
            "C:\\Windows\\Fonts\\gulim.ttc",
        ]
    } else if cfg!(target_os = "android") {
        &[
            "/system/fonts/NotoSansCJK-Regular.ttc",
            "/system/fonts/NotoSansKR-Regular.otf",
            "/system/fonts/SamsungNeoGothic-Regular.ttf",
            "/system/fonts/DroidSansFallback.ttf",
        ]
    } else {
        &[
            "/System/Library/Fonts/AppleSDGothicNeo.ttc",
            "/System/Library/Fonts/Supplemental/AppleGothic.ttf",
        ]
    };

    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts.font_data.insert(
                "korean_sys".to_string(),
                Arc::new(FontData::from_owned(bytes)),
            );
            if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
                prop.insert(0, "korean_sys".to_string());
            }
            if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
                mono.push("korean_sys".to_string());
            }
            ctx.set_fonts(fonts);
            break;
        }
    }
}

pub fn configure_instrument_visuals(ctx: &egui::Context) {
    // Force dark instrument theme regardless of OS Light/Dark appearance
    ctx.set_theme(egui::Theme::Dark);

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::BLACK;
    visuals.window_fill = Color32::from_rgb(14, 19, 28);
    visuals.extreme_bg_color = Color32::BLACK;
    visuals.faint_bg_color = Color32::from_rgb(16, 22, 32);

    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(18, 24, 36);
    visuals.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(18, 24, 36);
    visuals.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(1.0, Color32::from_rgb(48, 62, 82));
    visuals.widgets.noninteractive.fg_stroke =
        egui::Stroke::new(1.0, Color32::from_rgb(205, 218, 235));
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(2);

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(28, 37, 52);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(28, 37, 52);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, Color32::from_rgb(56, 74, 98));
    visuals.widgets.inactive.fg_stroke =
        egui::Stroke::new(1.0, Color32::from_rgb(224, 234, 246));
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 52, 74);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(38, 52, 74);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, Color32::from_rgb(96, 155, 215));
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.2, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);

    visuals.widgets.active.bg_fill = Color32::from_rgb(36, 82, 132);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(36, 82, 132);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, Color32::from_rgb(120, 195, 255));
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.5, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);

    visuals.widgets.open.bg_fill = Color32::from_rgb(32, 46, 68);
    visuals.widgets.open.weak_bg_fill = Color32::from_rgb(32, 46, 68);
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, Color32::from_rgb(96, 165, 230));
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.corner_radius = CornerRadius::same(3);

    visuals.window_corner_radius = CornerRadius::same(4);
    visuals.menu_corner_radius = CornerRadius::same(3);
    visuals.selection.bg_fill = Color32::from_rgb(32, 98, 168);

    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
    });
}

#[cfg(target_os = "android")]
static ANDROID_SAFE_INSETS_PX: [std::sync::atomic::AtomicI32; 4] = [
    std::sync::atomic::AtomicI32::new(0),
    std::sync::atomic::AtomicI32::new(0),
    std::sync::atomic::AtomicI32::new(0),
    std::sync::atomic::AtomicI32::new(0),
];

pub fn android_safe_insets_pts(pixels_per_point: f32) -> (f32, f32, f32, f32) {
    #[cfg(target_os = "android")]
    {
        use std::sync::atomic::Ordering;
        let ppp = pixels_per_point.max(1.0);
        let l = ANDROID_SAFE_INSETS_PX[0].load(Ordering::Relaxed).max(0) as f32 / ppp;
        let t = ANDROID_SAFE_INSETS_PX[1].load(Ordering::Relaxed).max(0) as f32 / ppp;
        let r = ANDROID_SAFE_INSETS_PX[2].load(Ordering::Relaxed).max(0) as f32 / ppp;
        let b = ANDROID_SAFE_INSETS_PX[3].load(Ordering::Relaxed).max(0) as f32 / ppp;
        (l, t, r, b)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = pixels_per_point;
        (0.0, 0.0, 0.0, 0.0)
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sdrsweeper_app_MainActivity_nativeSetSafeInsets(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    use std::sync::atomic::Ordering;
    ANDROID_SAFE_INSETS_PX[0].store(left.max(0), Ordering::Relaxed);
    ANDROID_SAFE_INSETS_PX[1].store(top.max(0), Ordering::Relaxed);
    ANDROID_SAFE_INSETS_PX[2].store(right.max(0), Ordering::Relaxed);
    ANDROID_SAFE_INSETS_PX[3].store(bottom.max(0), Ordering::Relaxed);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sdrsweeper_app_MainActivity_nativeSetHackRfFd(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
    fd: i32,
) {
    hackrf::set_android_usb_fd(fd);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sdrsweeper_app_MainActivity_nativeClearHackRfFd(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) {
    hackrf::clear_android_usb_fd();
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let mut options = eframe::NativeOptions::default();
    options.android_app = Some(app);

    let _ = eframe::run_native(
        "SDRSweeper",
        options,
        Box::new(|cc| {
            install_korean_fonts(&cc.egui_ctx);
            configure_instrument_visuals(&cc.egui_ctx);
            Ok(Box::new(SdrSweeperApp::new(cc)))
        }),
    );
}

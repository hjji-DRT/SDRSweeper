#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

use std::sync::Arc;

use eframe::egui;
use sdr_sweeper::{
    SdrSweeperApp, configure_instrument_visuals, hackrf, install_korean_fonts, pluto,
};

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--probe") {
        match hackrf::probe_hackrf_once() {
            Ok(info) => {
                println!("HACKRF_PROBE_OK: {}", info);
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("HACKRF_PROBE_ERR: {}", err);
                std::process::exit(1);
            }
        }
    }

    if std::env::args().any(|a| a == "--probe-pluto") {
        match pluto::probe_pluto_once("192.168.2.1") {
            Ok(info) => {
                println!("PLUTO_PROBE_OK: {}", info);
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("PLUTO_PROBE_ERR: {}", err);
                std::process::exit(1);
            }
        }
    }

    let app_icon = Arc::new(egui::IconData {
        rgba: include_bytes!("../assets/icon_128.rgba").to_vec(),
        width: 128,
        height: 128,
    });

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SDRSweeper - RF Spectrum & Waterfall Analyzer")
            .with_icon(app_icon)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([860.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "SDRSweeper",
        options,
        Box::new(|cc| {
            install_korean_fonts(&cc.egui_ctx);
            configure_instrument_visuals(&cc.egui_ctx);
            Ok(Box::new(SdrSweeperApp::new(cc)))
        }),
    )
}

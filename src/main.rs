#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assistant;
mod audio;
mod cancellation;
mod chat;
mod chat_panel;
mod claude;
mod command;
mod conversation;
mod help;
mod history;
mod icon_button;
mod listener;
mod percent;
mod phrases;
mod playback;
mod process;
mod sentences;
mod session;
mod settings;
mod space_between;
mod speech;
mod theme;
mod toggle;
mod voice;
mod voices;
mod whisper;
mod yelp;

use std::path::PathBuf;

use audio::Source;
use eframe::egui;

fn main() -> eframe::Result {
    let source = source_from_args();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 680.0])
            .with_icon(icon())
            .with_min_inner_size([380.0, 360.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Jarvis",
        options,
        Box::new(|cc| Ok(Box::new(app::JarvisApp::new(cc, source)))),
    )
}

fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the bundled icon is a valid PNG")
}

fn source_from_args() -> Source {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|flag| flag == "--replay") {
        return Source::Files(args.map(PathBuf::from).collect());
    }
    Source::Microphone
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod app;
mod app_volumes;
mod assistant;
mod audio;
mod background;
mod button_icon;
mod cancellation;
mod caption_file;
mod caption_panel;
mod chat;
mod chat_panel;
mod closeups;
mod command;
mod computer;
mod computer_audio;
mod control;
mod conversation;
mod conversation_view;
mod copy_button;
mod focus;
mod help;
mod history;
mod icon_button;
mod left_panels;
mod listener;
mod percent;
mod phrases;
mod playback;
mod process;
mod screen;
mod screen_capture;
mod screen_panel;
mod sentence_buffer;
mod sentences;
mod session;
mod settings;
mod settings_row;
mod space_between;
mod speech;
mod step;
mod tempo;
mod theme;
mod timeline;
mod toggle;
mod transcript;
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
            .with_inner_size([1440.0, 860.0])
            .with_icon(icon())
            .with_min_inner_size([380.0, 360.0]),
        persistence_path: process::data_folder()
            .ok()
            .map(|folder| folder.join("window.ron")),
        ..Default::default()
    };

    eframe::run_native(
        "Jarvis",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, source)))),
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

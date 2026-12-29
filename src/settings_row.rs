use eframe::egui::{ComboBox, RichText, Slider, Ui};

use crate::settings::{Provider, SPEEDS, Settings};
use crate::space_between::space_between;
use crate::theme::{ERROR, MUTED};
use crate::voices::Sample;

pub fn show(ui: &mut Ui, settings: &mut Settings, voices: &[Sample], error: Option<&str>) {
    const ROW_HEIGHT: f32 = 32.0;
    let mut provider = settings.provider;
    let mut speed = settings.voice_speed;
    let mut volume = settings.voice_volume;
    let mut voice = settings.voice.clone();
    let mut seriousness = settings.seriousness;
    let providers = Provider::ALL.map(|provider| (provider, provider.label()));
    let choice = settings.choice();
    let model = choice.make_valid(provider);
    let models: Vec<_> = provider
        .models()
        .iter()
        .map(|model| (model.id.to_owned(), model.label))
        .collect();
    let efforts: Vec<_> = model
        .efforts
        .iter()
        .map(|effort| (*effort, effort.label()))
        .collect();

    space_between(
        ui,
        ROW_HEIGHT,
        [
            &mut |ui| {
                picker(ui, "AI", 110.0, &mut provider, &providers);
                ui.add_space(12.0);
                seriousness_slider(ui, &mut seriousness);
            },
            &mut |ui| {
                picker(ui, "Model", 230.0, &mut choice.model, &models);
                ui.add_space(12.0);
                picker(ui, "Effort", 130.0, &mut choice.effort, &efforts);
            },
            &mut |ui| {
                if !voices.is_empty() {
                    voice_picker(ui, &mut voice, voices);
                    ui.add_space(12.0);
                }
                speed_slider(ui, &mut speed);
                ui.add_space(12.0);
                volume_slider(ui, &mut volume);
            },
        ],
    );
    settings.provider = provider;
    settings.voice_speed = speed;
    settings.voice_volume = volume;
    settings.voice = voice;
    settings.seriousness = seriousness;
    if let Some(error) = error {
        ui.label(RichText::new(error).color(ERROR));
    }
}

fn seriousness_slider(ui: &mut Ui, seriousness: &mut u8) {
    ui.label(RichText::new("Seriousness").size(14.0));
    ui.spacing_mut().slider_width = 90.0;
    ui.add(
        Slider::new(seriousness, 0..=100)
            .suffix("%")
            .trailing_fill(true),
    )
    .on_hover_text("0% only jokes around. 100% is brief and precise.");
}

fn voice_picker(ui: &mut Ui, selected: &mut String, voices: &[Sample]) {
    ui.label(RichText::new("Voice").size(14.0));
    ComboBox::from_id_salt("voice")
        .width(130.0)
        .height(480.0)
        .selected_text(selected.as_str())
        .show_ui(ui, |ui| {
            for group in voices.chunk_by(|one, next| one.category == next.category) {
                ui.label(RichText::new(&group[0].category).size(12.0).color(MUTED));
                for voice in group {
                    ui.selectable_value(selected, voice.name.clone(), &voice.name);
                }
                ui.add_space(6.0);
            }
        });
}

fn speed_slider(ui: &mut Ui, speed: &mut f32) {
    ui.label(RichText::new("Voice speed").size(14.0));
    ui.spacing_mut().slider_width = 90.0;
    let slider = Slider::new(speed, SPEEDS)
        .step_by(0.05)
        .fixed_decimals(2)
        .suffix("×")
        .trailing_fill(true);
    ui.add(slider).on_hover_text(
        "How fast answers are read out. 1.00× is normal. Works while it is talking.",
    );
}

fn volume_slider(ui: &mut Ui, volume: &mut f32) {
    ui.label(RichText::new("Voice volume").size(14.0));
    ui.spacing_mut().slider_width = 90.0;
    let slider = Slider::new(volume, 0.0..=1.0)
        .step_by(0.05)
        .custom_formatter(|volume, _| format!("{:.0}%", volume * 100.0))
        .custom_parser(|text| Some(text.trim_end_matches('%').trim().parse::<f64>().ok()? / 100.0))
        .trailing_fill(true);
    ui.add(slider)
        .on_hover_text("How loud answers are read out. Works while it is talking.");
}

fn picker<T: Clone + PartialEq>(
    ui: &mut Ui,
    name: &str,
    width: f32,
    selected: &mut T,
    options: &[(T, &str)],
) {
    let current = options.iter().find(|(option, _)| option == selected);
    ui.label(RichText::new(name).size(14.0));
    ComboBox::from_id_salt(name)
        .width(width)
        .selected_text(current.map_or("", |(_, label)| label))
        .show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(selected, option.clone(), *label);
            }
        });
}

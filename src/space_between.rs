use eframe::egui::Ui;

const MIN_GAP: f32 = 16.0;

/// Spreads groups of controls across the full width, or stacks them when they do not fit.
pub fn space_between<const N: usize>(
    ui: &mut Ui,
    row_height: f32,
    groups: [&mut dyn FnMut(&mut Ui); N],
) {
    // Widths are only known after drawing, so each frame is laid out with those of the last one.
    let id = ui.scope_id().with("group widths");
    let known = ui.data(|data| data.get_temp::<[f32; N]>(id));
    let gap = known.map_or(MIN_GAP, |widths| {
        (ui.available_width() - widths.iter().sum::<f32>()) / (N - 1) as f32
    });

    let mut widths = [0.0; N];
    if gap < MIN_GAP {
        for (group, width) in groups.into_iter().zip(&mut widths) {
            *width = draw_group(ui, row_height, group);
        }
    } else {
        ui.horizontal(|ui| {
            let spacing = std::mem::take(&mut ui.spacing_mut().item_spacing.x);
            for (index, (group, width)) in groups.into_iter().zip(&mut widths).enumerate() {
                if index > 0 {
                    ui.add_space(gap);
                }
                *width = draw_group(ui, row_height, &mut |ui| {
                    ui.spacing_mut().item_spacing.x = spacing;
                    group(ui);
                });
            }
        });
    }

    if known != Some(widths) {
        ui.data_mut(|data| data.insert_temp(id, widths));
        ui.ctx().request_repaint();
    }
}

fn draw_group(ui: &mut Ui, row_height: f32, group: &mut dyn FnMut(&mut Ui)) -> f32 {
    ui.scope(|ui| {
        // A row starts out this tall, which centers text beside taller controls.
        let normal = std::mem::replace(&mut ui.spacing_mut().interact_size.y, row_height);
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = normal;
            group(ui);
        });
        row.response.rect.width()
    })
    .inner
}

//! Sonda headless: mide los rectángulos reales de los botones de transporte
//! de la barra minimalista, sin abrir ventana.
//!
//! Replica el estilo EXACTO de la aplicación (`apply_skin`): `item_spacing =
//! (8,6)` con `item_spacing.x = 6` en la barra, `button_padding = (10,6)`, y la
//! familia de fuente de iconos forzada (`icon_font`). Así se comprueba si los
//! botones encajan en sus ranuras `add_sized` o desbordan.
//!
//! Uso: `cargo run --release --example probe_layout`

use egui::{Context, RawInput, Rect, Vec2};

fn main() {
    let ctx = Context::default();

    // Fuente de iconos idéntica a la de la aplicación.
    let mut defs = egui::epaint::text::FontDefinitions::default();
    defs.families.insert(
        winamp_player::app::icon_font(),
        vec!["emoji-icon-font".to_string()],
    );
    ctx.set_fonts(defs);

    // Estilo idéntico al de `apply_skin`.
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    ctx.set_style(style);

    let input = RawInput {
        screen_rect: Some(Rect::from_min_max(
            egui::pos2(0.0, 0.0),
            egui::pos2(360.0, 40.0),
        )),
        ..Default::default()
    };

    let mut rows: Vec<(&str, egui::Rect)> = Vec::new();
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(egui::Color32::BLACK)
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0)),
            )
            .show(ctx, |ui| {
                rows.push(("panel", ui.min_rect()));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    // La barra minimalista usa botones compactos: el padding
                    // global (10,6) haría que un glifo de 15pt mida 27pt y
                    // desborde la ranura de 22pt, desalineando los botones.
                    ui.spacing_mut().button_padding = Vec2::new(6.0, 3.0);
                    rows.push(("fila", ui.min_rect()));

                    // transport_button("▣") con familia forzada, como en la app.
                    let btn = |icon: &str, size: f32| {
                        egui::Button::new(
                            egui::RichText::new(icon)
                                .size(size)
                                .family(winamp_player::app::icon_font()),
                        )
                    };

                    let r = ui.add_sized([26.0, 22.0], btn("▣", 15.0));
                    rows.push(("botón ▣ 26x22", r.rect));
                    let r = ui.add_sized([26.0, 22.0], btn("⏮", 15.0));
                    rows.push(("botón ⏮ 26x22", r.rect));
                    let play = egui::Button::new(
                        egui::RichText::new("▶")
                            .size(13.0)
                            .color(egui::Color32::BLACK)
                            .family(winamp_player::app::icon_font()),
                    )
                    .fill(egui::Color32::from_rgb(192, 76, 255));
                    let r = ui.add_sized([32.0, 22.0], play);
                    rows.push(("botón ▶ 32x22", r.rect));
                    let r = ui.add_sized([26.0, 22.0], btn("⏭", 15.0));
                    rows.push(("botón ⏭ 26x22", r.rect));
                    let r = ui.add(
                        egui::Label::new(egui::RichText::new("Título de pista").strong())
                            .truncate(),
                    );
                    rows.push(("título", r.rect));
                });
            });
    });

    for (name, r) in &rows {
        println!(
            "{:>16}: y={:6.2}..{:6.2}  (alto {:5.2}pt)  x={:6.2}..{:6.2}  (ancho {:5.2}pt)  centro_y={:6.2}",
            name,
            r.min.y,
            r.max.y,
            r.height(),
            r.min.x,
            r.max.x,
            r.width(),
            (r.min.y + r.max.y) / 2.0
        );
    }
}

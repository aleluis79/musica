//! Prueba de regresión de la alineación de la barra superior.
//!
//! El bug que protege: el selector de skins quedaba varios puntos **más
//! abajo** que los botones de la fila superior. La causa era propia de egui
//! 0.29: el botón del `ComboBox`, añadido en una fila horizontal, se desplaza
//! respecto al resto de controles porque calcula su rectángulo con
//! `available_rect_before_wrap`, cuya altura no coincide con la de la fila.
//! El arreglo en `app::App::render_skin_selector` es usar `ui.menu_button`
//! (el botón desplegable idiomático), que se alinea exactamente con el resto.
//!
//! Esta prueba reconstruye la fila (logo + botones + selector de skins, con
//! el mismo estilo que aplica `apply_skin`) y verifica el invariante: el
//! selector comparte el centro vertical de los botones.

/// Reconstruye la fila superior y devuelve los rectángulos de los botones y
/// del selector de skins, en el mismo orden que en la aplicación.
fn measure_topbar() -> Vec<(&'static str, egui::Rect)> {
    let ctx = egui::Context::default();

    // Estilo idéntico al que aplica `apply_skin`.
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    ctx.set_style(style);

    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_max(
            egui::pos2(0.0, 0.0),
            egui::pos2(400.0, 200.0),
        )),
        ..Default::default()
    };

    let mut rects: Vec<(&'static str, egui::Rect)> = Vec::new();
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(egui::Color32::BLACK)
                    .inner_margin(14.0),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.colored_label(
                            egui::Color32::WHITE,
                            egui::RichText::new("winamp").heading().strong(),
                        );
                        ui.colored_label(egui::Color32::GRAY, "player · rust");
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = ui.selectable_label(false, "🎵");
                        rects.push(("playlist", r.rect));
                        let r = ui.selectable_label(false, "📌");
                        rects.push(("pin", r.rect));
                        let r = ui.add(egui::Button::new("▣").frame(true));
                        rects.push(("minimal", r.rect));

                        // Mismo patrón que `render_skin_selector`: el selector
                        // es un `menu_button` para quedar a la altura del resto.
                        let r = ui.menu_button("🎨 Classic", |ui| {
                            for name in ["Classic", "Neon"] {
                                let _ = ui.selectable_label(false, name);
                            }
                        });
                        rects.push(("skins", r.response.rect));
                    });
                });
            });
    });

    rects
}

fn center_y(r: egui::Rect) -> f32 {
    (r.min.y + r.max.y) / 2.0
}

/// El selector de skins debe quedar a la misma altura (mismo centro vertical)
/// que los botones de la fila superior.
#[test]
fn el_selector_de_skins_queda_a_la_altura_de_los_botones() {
    let rects = measure_topbar();

    let buttons: Vec<f32> = rects
        .iter()
        .filter(|(name, _)| *name != "skins")
        .map(|(_, r)| center_y(*r))
        .collect();
    let combo = rects
        .iter()
        .find(|(name, _)| *name == "skins")
        .map(|(_, r)| center_y(*r))
        .expect("debe estar el selector de skins");

    let avg = buttons.iter().sum::<f32>() / buttons.len() as f32;
    assert!(
        (combo - avg).abs() < 0.5,
        "el selector de skins (y={combo:.2}) no queda a la altura de los botones (y≈{avg:.2})"
    );
}
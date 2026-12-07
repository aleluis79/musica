//! Prueba de regresión del layout de la barra minimalista.
//!
//! El bug que protege: los botones de transporte de la barra minimalista
//! quedaban **desalineados** de forma visible. La causa era que el padding
//! global del skin (10, 6) hacía que un glifo de 15pt midiera 27pt y
//! desbordara la ranura de 22pt de `add_sized`; como `add_sized` devuelve el
//! rectángulo *natural* del widget, el desbordamiento desplazaba cada botón.
//!
//! Esta prueba reconstruye la fila de la barra (mismas constantes públicas que
//! [`winamp_player::app`]) y verifica el invariante: todos los botones caben en
//! su ranura y comparten el mismo centro vertical. Si alguien vuelve a subir el
//! padding o a reducir la ranura, la prueba falla.

use winamp_player::app::{
    icon_font, MINIMAL_BUTTON_PADDING, MINIMAL_BUTTON_WIDTH, MINIMAL_PLAY_WIDTH,
    MINIMAL_SLOT_HEIGHT,
};

/// Reconstruye la fila de botones de la barra minimalista y devuelve los
/// rectángulos de los cuatro botones y del título, en orden.
fn measure_minimal_row(playing: bool) -> Vec<(&'static str, egui::Rect)> {
    let ctx = egui::Context::default();

    // Fuente de iconos idéntica a la de la aplicación.
    let mut defs = egui::epaint::text::FontDefinitions::default();
    defs.families
        .insert(icon_font(), vec!["emoji-icon-font".to_string()]);
    ctx.set_fonts(defs);

    // Estilo base idéntico al de `apply_skin`; la barra sobreescribe el
    // padding de botones con el valor compacto, exactamente como en la app.
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    ctx.set_style(style);

    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_max(
            egui::pos2(0.0, 0.0),
            egui::pos2(360.0, 40.0),
        )),
        ..Default::default()
    };

    let mut rects: Vec<(&'static str, egui::Rect)> = Vec::new();
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(egui::Color32::BLACK)
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.spacing_mut().button_padding = MINIMAL_BUTTON_PADDING;

                    // Mismo constructor que `transport_button` en la app.
                    let transport = |icon: &str| {
                        egui::Button::new(egui::RichText::new(icon).size(15.0).family(icon_font()))
                    };

                    let r =
                        ui.add_sized([MINIMAL_BUTTON_WIDTH, MINIMAL_SLOT_HEIGHT], transport("▣"));
                    rects.push(("salir", r.rect));
                    let r =
                        ui.add_sized([MINIMAL_BUTTON_WIDTH, MINIMAL_SLOT_HEIGHT], transport("⏮"));
                    rects.push(("anterior", r.rect));

                    let play_icon = if playing { "⏸" } else { "▶" };
                    let play = egui::Button::new(
                        egui::RichText::new(play_icon)
                            .size(13.0)
                            .color(egui::Color32::BLACK)
                            .family(icon_font()),
                    )
                    .fill(egui::Color32::from_rgb(192, 76, 255));
                    let r = ui.add_sized([MINIMAL_PLAY_WIDTH, MINIMAL_SLOT_HEIGHT], play);
                    rects.push(("play", r.rect));

                    let r =
                        ui.add_sized([MINIMAL_BUTTON_WIDTH, MINIMAL_SLOT_HEIGHT], transport("⏭"));
                    rects.push(("siguiente", r.rect));

                    let r = ui.add(
                        egui::Label::new(egui::RichText::new("Título de pista").strong())
                            .truncate(),
                    );
                    rects.push(("título", r.rect));
                });
            });
    });

    rects
}

fn center_y(r: egui::Rect) -> f32 {
    (r.min.y + r.max.y) / 2.0
}

/// Los cuatro botones deben caber en su ranura de [`MINIMAL_SLOT_HEIGHT`].
#[test]
fn los_botones_caben_en_su_ranura() {
    for playing in [false, true] {
        let rects = measure_minimal_row(playing);
        for (name, r) in &rects {
            if *name == "título" {
                continue;
            }
            assert!(
                r.height() <= MINIMAL_SLOT_HEIGHT + 0.5,
                "el botón {name} mide {:?}pt de alto y desborda la ranura de {}pt",
                r.height(),
                MINIMAL_SLOT_HEIGHT
            );
        }
    }
}

/// Todos los botones comparten el mismo centro vertical (están alineados).
#[test]
fn los_botones_estan_alineados_verticalmente() {
    for playing in [false, true] {
        let rects = measure_minimal_row(playing);
        let buttons: Vec<f32> = rects
            .iter()
            .filter(|(name, _)| *name != "título")
            .map(|(_, r)| center_y(*r))
            .collect();

        let first = buttons[0];
        for (i, &cy) in buttons.iter().enumerate() {
            assert!(
                (cy - first).abs() < 0.5,
                "en el modo playing={playing} el botón {} está en y={cy:.2} y el primero en y={first:.2}",
                i,
            );
        }
    }
}

/// El título queda centrado a la misma altura que los botones.
#[test]
fn el_titulo_queda_centrado_con_los_botones() {
    let rects = measure_minimal_row(false);
    let buttons: Vec<f32> = rects
        .iter()
        .filter(|(name, _)| *name != "título")
        .map(|(_, r)| center_y(*r))
        .collect();
    let title = rects
        .iter()
        .find(|(name, _)| *name == "título")
        .map(|(_, r)| center_y(*r))
        .expect("debe estar el título");

    let avg = buttons.iter().sum::<f32>() / buttons.len() as f32;
    assert!(
        (title - avg).abs() < 1.5,
        "el título (y={title:.2}) no queda centrado con los botones (y≈{avg:.2})"
    );
}

//! Regresión del pánico «FontFamily::Name(..) is not bound to any fonts».
//!
//! Ocurrió porque `Context::set_fonts` POSPONE el cambio hasta el siguiente
//! `begin_pass`: al llamarse desde dentro de `update` (que ya ocurre dentro de un
//! pass), el primer frame se dibujaba con las fuentes por defecto y egui no tenía
//! enlazada la familia de los iconos de transporte. La corrección fue registrarla
//! en `App::new`, que se ejecuta antes del bucle de eventos.
//!
//! Este test comprueba la ruta de producción (`install_icon_fonts`) y dibuja un
//! frame con los iconos de transporte, que es exactamente la operación que paniquea.

use egui::{epaint::text::Fonts, Context, FontId, RawInput, Rect};
use winamp_player::app::{icon_font, install_icon_fonts};

const TRANSPORT_ICONS: [char; 6] = ['▣', '⏮', '⏭', '⏸', '▶', '⏹'];

#[test]
fn registrar_las_fuentes_antes_del_primer_pass_permite_dibujar_los_iconos() {
    let ctx = Context::default();

    // Igual que hace `App::new`: registrar las fuentes antes del primer pass.
    install_icon_fonts(&ctx);

    let input = RawInput {
        screen_rect: Some(Rect::from_min_max(
            egui::pos2(0.0, 0.0),
            egui::pos2(360.0, 40.0),
        )),
        ..Default::default()
    };

    // Si la familia no estuviera enlazada, este frame paniquea dentro de egui
    // al resolver la fuente de cada botón.
    ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for icon in TRANSPORT_ICONS {
                ui.add(egui::Button::new(
                    egui::RichText::new(icon.to_string()).family(icon_font()),
                ));
            }
        });
    });

    // Tras el pass, los glifos deben resolver dentro de la fuente de iconos.
    ctx.fonts(|fonts: &Fonts| {
        let id = FontId::new(15.0, icon_font());
        for icon in TRANSPORT_ICONS {
            assert!(
                fonts.has_glyph(&id, icon),
                "el glifo {icon:?} no resuelve en la fuente de iconos"
            );
        }
    });
}

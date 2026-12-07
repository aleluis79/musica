//! Determina qué fuente resuelve cada glifo de la UI y sus métricas de fila.
//!
//! Uso: `cargo run --release --example probe_fonts`

use egui::epaint::text::{FontDefinitions, FontFamily, FontId};

/// Construye un `Fonts` con una única fuente en la cadena proporcional.
fn sola_fuente(
    defs: &FontDefinitions,
    nombre: &str,
    ppp: f32,
    max_side: usize,
) -> egui::epaint::text::Fonts {
    let mut solo = FontDefinitions::default();
    solo.families.clear();
    solo.families
        .insert(FontFamily::Proportional, vec![nombre.to_string()]);
    let mut datos = defs.font_data.clone();
    datos.retain(|k, _| k == nombre);
    solo.font_data = datos;
    egui::epaint::text::Fonts::new(ppp, max_side, solo)
}

fn main() {
    let defs = FontDefinitions::default();
    let ppp = 1.0_f32;
    let max_side = 2048_usize;

    let glifos: &[(char, &str)] = &[
        ('\u{25A3}', "\u{25a3} cuadro (minimalista)"),
        ('\u{23EE}', "\u{23ee} anterior"),
        ('\u{23ED}', "\u{23ed} siguiente"),
        ('\u{23F8}', "\u{23f8} pausa"),
        ('\u{25B6}', "\u{25b6} play"),
        ('\u{23F9}', "\u{23f9} stop"),
    ];

    // En la cadena por defecto, el primer nombre de la familia es el que tiene
    // prioridad; probamos cada fuente por separado en ese mismo orden.
    println!(
        "--- cadena Proportional por defecto: {:?} ---",
        defs.families[&FontFamily::Proportional]
    );
    for &(c, nombre) in glifos {
        let mut quien = None;
        for name in &defs.families[&FontFamily::Proportional] {
            let f = sola_fuente(&defs, name, ppp, max_side);
            if f.has_glyph(&FontId::new(15.0, FontFamily::Proportional), c) {
                quien = Some(name.as_str());
                break;
            }
        }
        println!("  {nombre}: resuelve en {}", quien.unwrap_or("NINGUNA (!)"));
    }

    // Alturas de fila de cada fuente implicada.
    println!("--- row_height por fuente (pt) ---");
    for nombre in [
        "Ubuntu-Light",
        "NotoEmoji-Regular",
        "emoji-icon-font",
        "Hack",
    ] {
        let f = sola_fuente(&defs, nombre, ppp, max_side);
        for size in [15.0_f32, 13.0] {
            let rh = f.row_height(&FontId::new(size, FontFamily::Proportional));
            println!("  {nombre:20} {size:>4}pt -> fila {rh:.2}pt");
        }
    }
}

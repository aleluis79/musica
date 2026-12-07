//! Escanea qué fuente de la cadena proporcional contiene cada codepoint.
//!
//! Uso: `cargo run --release --example probe_cmap`

use egui::epaint::text::{FontDefinitions, FontFamily, FontId};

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
    let fuentes = ["Ubuntu-Light", "NotoEmoji-Regular", "emoji-icon-font"];
    let fons: Vec<_> = fuentes
        .iter()
        .map(|n| sola_fuente(&defs, n, 1.0, 2048))
        .collect();

    // Codepoints de interés: transporte, minimalista y otros iconos de la UI.
    let cps: &[u32] = &[
        0x23EE,  // ⏮ anterior
        0x23ED,  // ⏭ siguiente (el que usa la app)
        0x23F8,  // ⏸ pausa
        0x23F9,  // ⏹ stop
        0x23F5,  // ⏵ play (pequeño)
        0x25B6,  // ▶ play (triángulo)
        0x25C0,  // ◀ reverse
        0x23FA,  // ⏺ grab/play-circle?
        0x23EA,  // ⏪ rewind
        0x23EB,  // ⏫ fast-up
        0x25A3,  // ▣ cuadro
        0x25AD,  // ▭ rectángulo
        0x2715,  // ✕
        0x00D7,  // × multiplicación
        0x266A,  // ♪
        0x1F3B5, // 🎵
        0x1F4CC, // 📌
        0x1F3A8, // 🎨
        0x1F500, // 🔀
        0x1F50A, // 🔊
        0x23E9,  // ⏩
        0x23EC,  // ⏬
        0x23EB2, // (inválido, se ignora)
    ];

    println!(
        "{:<8} {:>6}  {}",
        "cp",
        "char",
        fuentes
            .iter()
            .map(|f| format!("{f:<18}"))
            .collect::<String>()
    );
    for &cp in cps {
        let Some(c) = char::from_u32(cp) else {
            continue;
        };
        let marks: Vec<String> = fons
            .iter()
            .map(|f| {
                if f.has_glyph(&FontId::new(15.0, FontFamily::Proportional), c) {
                    "SI".to_string()
                } else {
                    "--".to_string()
                }
            })
            .collect();
        println!("{:#08X}   {}    {}", cp, c, marks.join("  "));
    }
}

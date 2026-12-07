//! Verificación de regresión: todos los glifos (iconos/símbolos) usados en la
//! interfaz deben poder resolverse con las fuentes embebidas por defecto de
//! egui (cadena de fallback Ubuntu-Light → NotoEmoji → emoji-icon-font).
//!
//! Si un glifo no existe en ninguna fuente, egui dibuja un carácter de
//! reemplazo con métricas ajenas, lo que rompe la alineación de los botones.
//! Este test falla en tiempo de compilación/ejecución si eso ocurre.

use egui::epaint::text::{FontDefinitions, FontFamily, FontId, Fonts};

/// Iconos y símbolos usados en `src/app.rs` (transporte, barra superior,
/// cabecera de la playlist, botones y fila de pista).
const GLIFOS_UI: &[char] = &[
    // Transporte y barra superior
    '⏮',  // pista anterior
    '⏭',  // pista siguiente
    '⏸',  // pausa
    '⏹',  // detener
    '▶',  // reproducir
    '🎵', // toggle de la lista de reproducción
    '📌', // siempre encima
    '▣',  // modo minimalista
    '🎨', // selector de skin
    '🔀', // aleatorio
    '🔊', // volumen
    // Cabecera y barra de herramientas de la playlist
    '⏫', // expandir lista
    '⏬', // colapsar lista
    '🗀',  // añadir carpeta
    '🗑',  // limpiar
    // Fila de pista
    '♪', // duración de pista
    '×', // quitar de la lista
];

#[test]
fn todos_los_glifos_de_la_ui_tienen_fuente() {
    let fonts = Fonts::new(1.0, 2048, FontDefinitions::default());
    let font_id = FontId::new(15.0, FontFamily::Proportional);

    let mut sin_fuente = Vec::new();
    for &c in GLIFOS_UI {
        if !fonts.has_glyph(&font_id, c) {
            sin_fuente.push(c);
        }
    }

    assert!(
        sin_fuente.is_empty(),
        "Estos glifos no existen en ninguna fuente embebida y se dibujarían \
         como carácter de reemplazo (rompiendo la alineación): {:?}. \
         Sustitúyelos en src/app.rs por glifos disponibles.",
        sin_fuente
            .iter()
            .map(|c| format!("{:?} U+{:04X}", c, *c as u32))
            .collect::<Vec<_>>()
    );
}

#[test]
fn los_glifos_de_transporte_comparten_la_misma_fuente() {
    // Regresión: ▶ (U+25B6) también existe en NotoEmoji-Regular y la cadena
    // por defecto de egui comprueba esa fuente primero, por lo que el glifo de
    // «play» se dibujaría con métricas de fila distintas que las de ⏮ ⏭ ⏸ ▣
    // (exclusivos de emoji-icon-font), desalineando los botones de transporte
    // en vertical. La app lo evita forzando la familia `icon_font()` (solo
    // emoji-icon-font); aquí se comprueba que TODOS los glifos de transporte
    // existen en esa fuente, de modo que comparten métricas idénticas.
    use winamp_player::app::icon_font;

    let mut defs = FontDefinitions::default();
    defs.families
        .insert(icon_font(), vec!["emoji-icon-font".to_string()]);
    let fonts = Fonts::new(1.0, 2048, defs);
    let font_id = FontId::new(15.0, icon_font());

    let transporte = ['▣', '⏮', '⏭', '⏸', '▶', '⏹'];
    let fuera: Vec<char> = transporte
        .iter()
        .copied()
        .filter(|&c| !fonts.has_glyph(&font_id, c))
        .collect();

    assert!(
        fuera.is_empty(),
        "Estos glifos de transporte no están en emoji-icon-font y se dibujarían \
         con métricas distintas (desalineando los botones): {:?}. \
         Sustitúyelos por glifos de emoji-icon-font en src/app.rs.",
        fuera
            .iter()
            .map(|c| format!("{:?} U+{:04X}", c, *c as u32))
            .collect::<Vec<_>>()
    );
}

#[test]
fn glifos_retirados_no_vuelven_a_usarse_por_accidente() {
    // Glifos que NO existen en las fuentes embebidas y que ya no deben
    // aparecer en la UI. Se documentan aquí para no volver a elegirlos.
    let no_existentes = ['▭', '△', '▽', '🧹', '✕', '＋', '↑', '↓'];
    let fonts = Fonts::new(1.0, 2048, FontDefinitions::default());
    let font_id = FontId::new(15.0, FontFamily::Proportional);
    for &c in &no_existentes {
        assert!(
            !fonts.has_glyph(&font_id, c),
            "{:?} U+{:04X} ya tiene fuente embebida; este test puede \
             actualizarse.",
            c,
            c as u32
        );
    }
}

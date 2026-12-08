//! Punto de entrada de la aplicación Winamp Player.

use eframe::egui;

use winamp_player::app::{initial_window_size, under_wayland_native, App};
use winamp_player::config;

/// Tamaño inicial de la ventana según la configuración guardada: tiene en
/// cuenta si la lista quedó colapsada y si se salió en modo minimalista.
fn initial_size() -> [f32; 2] {
    let config = config::config_path()
        .ok()
        .and_then(|path| config::load(&path).ok())
        .unwrap_or_default();
    let (width, height) = initial_window_size(&config);
    [width, height]
}

fn main() -> eframe::Result {
    // El protocolo Wayland no tiene concepto de "siempre encima" y no permite
    // que un cliente redimensionne ventanas ya mapeadas. Cuando hay XWayland
    // disponible se fuerza el backend X11 (winit trata las variables de entorno
    // vacías como sin definir), donde el nivel de ventana y el redimensionado
    // sí funcionan. Así el botón 📌 y el colapso de la lista actúan en caliente,
    // sin necesidad de reiniciar el proceso.
    if under_wayland_native() && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        std::env::set_var("WAYLAND_DISPLAY", "");
    }

    // Ícono de la ventana/tarea (ecualizador verde estilo Winamp).
    // `eframe::icon_data` decodifica el PNG embebido en tiempo de compilación,
    // así que no hace falta ninguna dependencia extra de imágenes.
    let icon = std::sync::Arc::new(
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
            .expect("assets/icon.png debe ser un PNG válido"),
    );

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size(initial_size())
            // Ventana de tamaño fijo: sin maximizar ni redimensionar a mano.
            .with_resizable(false)
            .with_maximize_button(false)
            // Arranca sin fijar la ventana; el botón 📌 la fija en caliente.
            .with_window_level(egui::viewport::WindowLevel::Normal)
            .with_title("Winamp Player — Rust"),
        ..Default::default()
    };

    eframe::run_native(
        "Winamp Player",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

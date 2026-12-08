//! Interfaz gráfica inspirada en Winamp, construida con `egui`.
//!
//! Diseño clásico de dos zonas:
//! - Zona principal: información de la pista, visualizador, barra de
//!   progreso y controles de reproducción.
//! - Panel inferior: lista de reproducción con buscador y controles.
//!
//! Además existe un **modo minimalista**: la ventana se reduce a una única
//! barra horizontal con el transporte y el título de la pista actual.
//!
//! Toda la apariencia se deriva del skin activo (ver [`crate::skin`]).

use std::time::{Duration, Instant};

use eframe::egui;

use crate::audio::{AudioEngine, PlaybackState};
use crate::config::{self, AppConfig};
use crate::library;
use crate::playlist::{format_duration, Playlist};
use crate::skin::{Palette, SkinManager};

/// Número de barras del visualizador.
const NUM_BARS: usize = 28;
/// Ancho aproximado de la ventana principal.
pub const DEFAULT_WIDTH: f32 = 440.0;
/// Alto aproximado de la ventana principal con la lista expandida.
pub const DEFAULT_HEIGHT: f32 = 640.0;
/// Alto de la ventana con la lista colapsada (solo la zona principal).
pub const COLLAPSED_HEIGHT: f32 = 420.0;
/// Ancho de la ventana en modo minimalista (una sola barra).
pub const MINIMAL_WIDTH: f32 = 360.0;
/// Alto de la ventana en modo minimalista (una sola barra).
pub const MINIMAL_HEIGHT: f32 = 40.0;
/// Alto de los botones de transporte de la barra minimalista (en puntos).
///
/// `add_sized` devuelve el rectángulo *natural* del widget, así que si el
/// contenido (glifo + padding) no cabe en esta altura el botón desborda la
/// ranura y queda desalineado. Debe ser al menos la altura de un glifo de 15pt
/// más el padding vertical de [`MINIMAL_BUTTON_PADDING`].
pub const MINIMAL_SLOT_HEIGHT: f32 = 22.0;
/// Ancho de los botones de transporte normales (▣ ⏮ ⏭) de la barra minimalista.
pub const MINIMAL_BUTTON_WIDTH: f32 = 26.0;
/// Ancho del botón de reproducir/pausa de la barra minimalista (algo más ancho).
pub const MINIMAL_PLAY_WIDTH: f32 = 32.0;
/// Padding de los botones de la barra minimalista.
///
/// El padding global del skin (10, 6) haría que un glifo de 15pt midiera 27pt y
/// desbordara [`MINIMAL_SLOT_HEIGHT`], desalineando los botones. Este valor
/// compacto es lo que les permite caber y quedar centrados de forma idéntica.
pub const MINIMAL_BUTTON_PADDING: egui::Vec2 = egui::vec2(6.0, 3.0);

/// Tamaño de ventana correspondiente a cada combinación de modos.
fn window_size_for(minimal: bool, show_playlist: bool) -> (f32, f32) {
    if minimal {
        (MINIMAL_WIDTH, MINIMAL_HEIGHT)
    } else if show_playlist {
        (DEFAULT_WIDTH, DEFAULT_HEIGHT)
    } else {
        (DEFAULT_WIDTH, COLLAPSED_HEIGHT)
    }
}

/// Tamaño inicial de la ventana según la configuración persistida.
pub fn initial_window_size(config: &AppConfig) -> (f32, f32) {
    window_size_for(config.minimal_mode, config.show_playlist)
}

/// Acciones pendientes que se ejecutan tras el render (p. ej. abrir diálogos,
/// que no deben ejecutarse dentro del pintado).
#[derive(Debug, Default, PartialEq)]
enum PendingAction {
    #[default]
    None,
    AddFiles,
    AddFolder,
}

/// Estado y lógica de la aplicación de egui.
pub struct App {
    engine: Option<AudioEngine>,
    audio_error: Option<String>,
    playlist: Playlist,
    skin_manager: SkinManager,
    palette: Palette,
    amplitude_rx: Option<std::sync::mpsc::Receiver<f32>>,
    bars: Vec<f32>,
    /// Filtro de texto de la lista de reproducción.
    filter: String,
    /// Pista actualmente en reproducción (índice en la playlist).
    playing_index: Option<usize>,
    /// Valor temporal del slider de búsqueda mientras se arrastra.
    seek_drag: Option<f32>,
    /// Momento del último cambio de nivel de visualizador (para decaimiento).
    last_frame: Instant,
    status: String,
    pending: PendingAction,
    config_path: std::path::PathBuf,
    dirty: bool,
    /// Si la ventana permanece siempre por encima de las demás.
    always_on_top: bool,
    /// Si el panel inferior con la lista de reproducción está visible.
    show_playlist: bool,
    /// Modo minimalista: la ventana es una única barra horizontal.
    minimal_mode: bool,
}

/// Indica si el proceso corre con el backend Wayland nativo, en el que el
/// compositor gestiona el apilado de ventanas y no existe el concepto
/// "siempre encima".
pub fn under_wayland_native() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

impl App {
    /// Crea la aplicación cargando la configuración persistida.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Las fuentes se registran AQUÍ, antes del primer `begin_pass`.
        install_icon_fonts(&cc.egui_ctx);

        let config_path =
            config::config_path().unwrap_or_else(|_| std::path::PathBuf::from(config::CONFIG_FILE));
        let mut config = config::load(&config_path).unwrap_or_default();

        let mut skin_manager = SkinManager::new();
        if let Ok(dir) = config::user_skins_dir() {
            skin_manager.load_skins_from_dir(&dir);
        }
        if !skin_manager.set_current(&config.skin) {
            config.skin = skin_manager.current_name().to_uppercase();
        }
        let palette = skin_manager.palette();

        let mut playlist = Playlist::new();
        playlist.extend(config.tracks.clone());
        playlist.set_shuffle(config.shuffle);
        playlist.set_repeat(config.repeat);

        let mut engine = AudioEngine::new().ok();
        if let Some(engine) = engine.as_mut() {
            engine.set_volume(config.volume);
        }
        let audio_error = engine.is_none().then(|| {
            "No se encontró dispositivo de audio; el reproductor funcionará limitado.".to_string()
        });

        let amplitude_rx = engine.as_mut().map(AudioEngine::amplitude_receiver);

        Self {
            engine,
            audio_error,
            playlist,
            skin_manager,
            palette,
            amplitude_rx,
            bars: vec![0.0; NUM_BARS],
            filter: String::new(),
            playing_index: None,
            seek_drag: None,
            last_frame: Instant::now(),
            status: String::new(),
            pending: PendingAction::None,
            config_path,
            dirty: false,
            // Arranca sin fijar la ventana; el botón 📌 la fija en caliente.
            always_on_top: false,
            show_playlist: config.show_playlist,
            minimal_mode: config.minimal_mode,
        }
    }

    // ----- Lógica de reproducción -----

    /// Inicia la reproducción de la pista `index`.
    fn play_index(&mut self, index: usize) {
        let Some(track) = self.playlist.get(index).cloned() else {
            return;
        };
        // Mantiene sincronizada la posición de la playlist: sin esto, tras
        // Detener (o al reproducir sin selección) los botones ⏮/⏭ no tienen
        // referencia de dónde estamos y no hacen nada.
        if self.playlist.position() != Some(index) {
            self.playlist.select(index);
        }
        self.playing_index = Some(index);
        self.seek_drag = None;
        match &mut self.engine {
            Some(engine) => match engine.play(&track) {
                Ok(()) => {
                    self.amplitude_rx = Some(engine.amplitude_receiver());
                    self.status = format!("♪ {}", track.display());
                }
                Err(err) => {
                    self.status = format!("Error al reproducir {}: {err}", track.path.display());
                    self.playing_index = None;
                }
            },
            None => {
                self.status = "Sin dispositivo de audio disponible.".to_string();
                self.playing_index = None;
            }
        }
    }

    /// Avanza a la siguiente pista según shuffle/repeat.
    fn play_next(&mut self) {
        match self.playlist.next_track() {
            Some(index) => self.play_index(index),
            None => {
                self.playing_index = None;
                if let Some(engine) = &mut self.engine {
                    engine.stop();
                }
                self.status = "Fin de la lista de reproducción".to_string();
            }
        }
    }

    /// Retrocede a la pista anterior.
    fn play_previous(&mut self) {
        match self.playlist.previous_track() {
            Some(index) => self.play_index(index),
            None => self.status = "Inicio de la lista de reproducción".to_string(),
        }
    }

    fn toggle_play(&mut self) {
        if self.playing_index.is_some() {
            if let Some(engine) = &mut self.engine {
                // `toggle` ya aplica pausa/reanudación sobre la pista activa;
                // si no regresáramos, la pista se reiniciaría desde cero.
                engine.toggle();
                return;
            }
        }
        // Sin pista activa: reproducir la en reproducción, la seleccionada
        // (o la primera).
        if let Some(index) = self.playing_index.or(self.playlist.position()).or(Some(0)) {
            if self.playlist.get(index).is_some() {
                self.play_index(index);
            }
        }
    }

    fn stop(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.stop();
        }
        self.playlist.stop();
        self.playing_index = None;
        self.seek_drag = None;
    }

    /// Detecta el final de la pista y avanza automáticamente.
    fn poll_finish(&mut self) {
        let finished = self.engine.as_ref().is_some_and(AudioEngine::is_finished);
        if finished {
            self.play_next();
        }
    }

    /// Persiste la configuración actual.
    fn save_config(&self) {
        let config = AppConfig {
            skin: self.skin_manager.current_name().to_string(),
            volume: self.engine.as_ref().map_or(0.7, |e| e.volume()),
            repeat: self.playlist.repeat(),
            shuffle: self.playlist.shuffle(),
            show_playlist: self.show_playlist,
            minimal_mode: self.minimal_mode,
            tracks: self.playlist.tracks().to_vec(),
        };
        if let Err(err) = config::save(&self.config_path, &config) {
            eprintln!("no se pudo guardar la configuración: {err}");
        }
    }

    // ----- Render -----

    /// Registra la familia de fuente de los iconos de transporte (una sola vez).
    ///
    /// Ver [`icon_font`] para la explicación de por qué hace falta.
    /// Aplica la paleta del skin a los estilos de egui.
    fn apply_skin(&mut self, ctx: &egui::Context) {
        self.palette = self.skin_manager.palette();
        let p = self.palette;
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = p.background;
        visuals.window_fill = p.background;
        visuals.faint_bg_color = p.progress_bg;
        visuals.extreme_bg_color = p.background;
        visuals.selection.bg_fill = p.accent;
        visuals.selection.stroke = egui::Stroke::new(1.0, p.accent);
        visuals.hyperlink_color = p.accent;
        visuals.widgets.noninteractive.bg_fill = p.panel;
        visuals.widgets.inactive.bg_fill = p.surface;
        visuals.widgets.inactive.weak_bg_fill = p.surface;
        visuals.widgets.hovered.bg_fill = mix(p.surface, p.accent, 0.18);
        visuals.widgets.hovered.weak_bg_fill = mix(p.surface, p.accent, 0.18);
        visuals.widgets.active.bg_fill = mix(p.surface, p.accent, 0.35);
        visuals.widgets.active.weak_bg_fill = mix(p.surface, p.accent, 0.35);
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
        visuals.slider_trailing_fill = true;

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        ctx.set_visuals(visuals);
        ctx.set_style(style);
    }

    fn render(&mut self, ctx: &egui::Context) {
        self.apply_skin(ctx);
        self.poll_finish();
        self.update_visualizer();

        // Con la ventana sin foco, winit deja de enviar eventos y egui pausa
        // el repintado; el visualizador y la barra de progreso se congelarían.
        // Pedimos repintar ~30 veces por segundo mientras haya sonido para
        // que sigan animándose aunque la ventana esté en segundo plano.
        let playing = self
            .engine
            .as_ref()
            .is_some_and(|e| e.state() == PlaybackState::Playing);
        if playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }

        // Diálogos pendientes (fuera del pintado).
        match std::mem::take(&mut self.pending) {
            PendingAction::AddFiles => self.open_files_dialog(),
            PendingAction::AddFolder => self.open_folder_dialog(),
            PendingAction::None => {}
        }

        if self.minimal_mode {
            self.render_minimal_bar(ctx);
        } else {
            self.render_playlist_panel(ctx);
            self.render_main_area(ctx);
        }
        if self.dirty {
            self.dirty = false;
            self.save_config();
        }
    }

    /// Actualiza los niveles del visualizador a partir de los picos recibidos.
    fn update_visualizer(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().max(0.001);
        self.last_frame = now;

        // Leer todos los picos pendientes; quedarse con el máximo.
        let mut peak = 0.0f32;
        if let Some(rx) = &self.amplitude_rx {
            while let Ok(value) = rx.try_recv() {
                peak = peak.max(value);
            }
        }

        // Decaimiento exponencial hacia 0.
        let decay = (-3.0 * dt).exp();
        for bar in &mut self.bars {
            *bar *= decay;
        }

        // Distribuir el pico con un perfil "espectro" (graves más altos).
        for (i, bar) in self.bars.iter_mut().enumerate() {
            let weight = 0.35 + 0.65 * (1.0 - i as f32 / NUM_BARS as f32);
            let wobble =
                0.75 + 0.25 * ((now.elapsed().as_millis() as f32 / 90.0 + i as f32) % 2.0).sin();
            let target = peak * weight * wobble;
            *bar = bar.max(target);
        }
    }

    /// Zona principal: pista actual, visualizador, progreso y controles.
    fn render_main_area(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let radius = egui::Rounding::same(p.corner_radius);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(p.background)
                    .inner_margin(14.0),
            )
            .show(ctx, |ui| {
                // --- Barra superior: logo + selector de skin ---
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.colored_label(
                            p.accent,
                            egui::RichText::new("winamp").heading().strong(),
                        );
                        ui.colored_label(p.text_dim, "player · rust");
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let playlist_btn = ui
                            .selectable_label(self.show_playlist, "🎵")
                            .on_hover_text("Colapsar o expandir la lista de reproducción");
                        if playlist_btn.clicked() {
                            self.toggle_playlist(ctx);
                        }
                        let pin = ui
                            .selectable_label(self.always_on_top, "📌")
                            .on_hover_text("Permanecer siempre por encima de otras ventanas");
                        if pin.clicked() {
                            self.toggle_always_on_top(ctx);
                            ui.ctx().request_repaint();
                        }
                        if ui
                            .add(egui::Button::new("▣").frame(true))
                            .on_hover_text("Modo minimalista (una sola barra)")
                            .clicked()
                        {
                            self.toggle_minimal(ctx);
                        }
                        self.render_skin_selector(ui);
                    });
                });
                ui.add_space(8.0);

                // --- Información de la pista ---
                let current = self
                    .playing_index
                    .and_then(|i| self.playlist.get(i))
                    .cloned();

                // `Frame` ajusta su tamaño al contenido, así que el recuadro no
                // ocuparía todo el ancho de la ventana. Reservamos el fondo a
                // mano (igual que hace `Frame` internamente) para poder
                // estirarlo al ancho disponible.
                let avail = ui.available_rect_before_wrap();
                let bg_idx = ui.painter().add(egui::Shape::Noop);

                let (title, subtitle) = match &current {
                    Some(track) => (track.title.clone(), track.album.clone()),
                    None => (
                        "Sin pista".to_string(),
                        "Añade música desde la lista".to_string(),
                    ),
                };
                let title_resp = ui.colored_label(
                    p.text,
                    egui::RichText::new(title).size(18.0).strong().monospace(),
                );
                let subtitle_resp = if let Some(track) = &current {
                    ui.colored_label(
                        p.text_dim,
                        egui::RichText::new(format!(
                            "{} · {}",
                            track.artist,
                            if track.album.is_empty() { "—" } else { &track.album }
                        ))
                        .size(12.5),
                    )
                } else {
                    ui.colored_label(p.text_dim, egui::RichText::new(subtitle).size(12.5))
                };

                let content = title_resp.rect.union(subtitle_resp.rect);
                let margin = 12.0;
                let box_rect = egui::Rect::from_min_max(
                    egui::pos2(avail.min.x, content.min.y - margin),
                    egui::pos2(avail.max.x, content.max.y + margin),
                );
                ui.painter().set(
                    bg_idx,
                    egui::Shape::Rect(egui::epaint::RectShape::new(
                        box_rect,
                        radius,
                        p.panel,
                        ctx.style().visuals.widgets.noninteractive.bg_stroke,
                    )),
                );
                ui.add_space(8.0);

                // --- Visualizador ---
                let size = egui::vec2(ui.available_width(), 64.0);
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let painter = ui.painter_at(rect);
                self.render_visualizer(&painter, rect);
                ui.add_space(4.0);

                // --- Barra de progreso ---
                self.render_progress_bar(ui);

                // --- Controles ---
                self.render_controls(ui);

                if let Some(error) = &self.audio_error {
                    ui.colored_label(p.warning, error);
                } else if !self.status.is_empty() {
                    ui.colored_label(p.text_dim, &self.status);
                }
            });
    }

    /// Alterna el colapso de la lista de reproducción y ajusta el alto de la
    /// ventana para que ocupe justo lo necesario.
    fn toggle_playlist(&mut self, ctx: &egui::Context) {
        self.show_playlist = !self.show_playlist;
        self.dirty = true;
        let (width, height) = window_size_for(self.minimal_mode, self.show_playlist);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
        ctx.request_repaint();
    }

    /// Activa o desactiva el modo minimalista: la ventana se reduce (o se
    /// restaura) a una única barra horizontal con lo esencial.
    fn toggle_minimal(&mut self, ctx: &egui::Context) {
        self.minimal_mode = !self.minimal_mode;
        self.dirty = true;
        let (width, height) = window_size_for(self.minimal_mode, self.show_playlist);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
        ctx.request_repaint();
    }

    /// Modo minimalista: una única barra horizontal con el transporte y el
    /// título de la pista actual.
    fn render_minimal_bar(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let state = self
            .engine
            .as_ref()
            .map_or(PlaybackState::Stopped, |e| e.state());

        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(p.background)
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    // Botones compactos: el padding global del skin (10,6) hace
                    // que un glifo de 15pt mida 27pt y desborde la ranura de
                    // 22pt. Como `add_sized` devuelve el rectángulo *natural*
                    // del widget, el desbordamiento desplaza cada botón y los
                    // deja desalineados. Con padding reducido caben y quedan
                    // centrados de forma idéntica.
                    ui.spacing_mut().button_padding = MINIMAL_BUTTON_PADDING;

                    // El botón de salida va primero: el título truncado ocupa
                    // todo el espacio restante y quedaría fuera de la ventana
                    // si se colocara después.
                    if ui
                        .add_sized(
                            [MINIMAL_BUTTON_WIDTH, MINIMAL_SLOT_HEIGHT],
                            transport_button("▣"),
                        )
                        .on_hover_text("Volver al modo normal")
                        .clicked()
                    {
                        self.toggle_minimal(ctx);
                    }

                    if ui
                        .add_sized(
                            [MINIMAL_BUTTON_WIDTH, MINIMAL_SLOT_HEIGHT],
                            transport_button("⏮"),
                        )
                        .on_hover_text("Pista anterior")
                        .clicked()
                    {
                        self.play_previous();
                    }

                    let (icon, hint) = match state {
                        PlaybackState::Playing => ("⏸", "Pausa"),
                        _ => ("▶", "Reproducir"),
                    };
                    let play = egui::Button::new(
                        egui::RichText::new(icon)
                            .size(13.0)
                            .color(p.background)
                            .family(icon_font()),
                    )
                    .fill(p.accent);
                    if ui
                        .add_sized([MINIMAL_PLAY_WIDTH, MINIMAL_SLOT_HEIGHT], play)
                        .on_hover_text(hint)
                        .clicked()
                    {
                        self.toggle_play();
                        ui.ctx().request_repaint();
                    }

                    if ui
                        .add_sized(
                            [MINIMAL_BUTTON_WIDTH, MINIMAL_SLOT_HEIGHT],
                            transport_button("⏭"),
                        )
                        .on_hover_text("Pista siguiente")
                        .clicked()
                    {
                        self.play_next();
                    }

                    // Título de la pista actual; se trunca con "…" y al pasar
                    // el cursor se muestra el texto completo.
                    let title = self
                        .playing_index
                        .and_then(|i| self.playlist.get(i))
                        .map_or_else(|| "Sin pista".to_string(), |t| t.title.clone());
                    ui.add(egui::Label::new(egui::RichText::new(title).strong()).truncate());
                });
            });
    }

    /// Alterna que la ventana permanezca siempre por encima de las demás.
    ///
    /// Como `main` fuerza el backend X11/XWayland cuando está disponible, el
    /// nivel de ventana se aplica en caliente con un `ViewportCommand`. Solo
    /// bajo Wayland nativo (sin XWayland) el compositor lo ignora.
    fn toggle_always_on_top(&mut self, ctx: &egui::Context) {
        self.always_on_top = !self.always_on_top;

        let level = if self.always_on_top {
            egui::viewport::WindowLevel::AlwaysOnTop
        } else {
            egui::viewport::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));

        self.status = if self.always_on_top && under_wayland_native() {
            "Wayland nativo: el compositor impide fijar la ventana".to_string()
        } else if self.always_on_top {
            "Ventana siempre visible activada 📌".to_string()
        } else {
            "Ventana siempre visible desactivada".to_string()
        };
    }

    /// Selector desplegable de skins.
    fn render_skin_selector(&mut self, ui: &mut egui::Ui) {
        let current = self.skin_manager.current_name().to_string();
        let current_label = self
            .skin_manager
            .names()
            .into_iter()
            .find(|n| n.to_lowercase() == current)
            .unwrap_or_else(|| current.clone());

        // Se usa `menu_button` en vez de `ComboBox`: en egui 0.29 el botón del
        // `ComboBox`, añadido en una fila horizontal, se desplaza varios puntos
        // hacia abajo respecto al resto de controles (calcula su rectángulo con
        // `available_rect_before_wrap`, cuya altura no coincide con la de la
        // fila). `menu_button` es el botón desplegable idiomático y se alinea
        // exactamente con los demás (ver `tests/topbar_alignment.rs`).
        ui.menu_button(format!("🎨 {current_label}"), |ui| {
            let names = self.skin_manager.names();
            for name in &names {
                let selected = name.to_lowercase() == current;
                // `selectable_label` nunca marca `changed`; hay que usar
                // `clicked` para detectar la selección.
                if ui.selectable_label(selected, name).clicked() {
                    self.skin_manager.set_current(name);
                    self.dirty = true; // persistir el skin elegido
                    ui.ctx().request_repaint();
                }
            }
        });
    }

    /// Dibuja las barras del visualizador con degradado de acentos.
    fn render_visualizer(&self, painter: &egui::Painter, rect: egui::Rect) {
        let p = self.palette;
        painter.rect_filled(rect, egui::Rounding::same(6.0), p.panel);
        let gap = 3.0;
        let bar_width = (rect.width() - gap * (NUM_BARS as f32 + 1.0)) / NUM_BARS as f32;
        for (i, level) in self.bars.iter().enumerate() {
            let height = ((*level).clamp(0.0, 1.0) * (rect.height() - 6.0)).max(2.0);
            let x = rect.left() + gap + i as f32 * (bar_width + gap);
            let bar_rect = egui::Rect::from_min_max(
                egui::pos2(x, rect.bottom() - 3.0 - height),
                egui::pos2(x + bar_width, rect.bottom() - 3.0),
            );
            let color = mix(p.accent_secondary, p.accent, i as f32 / NUM_BARS as f32);
            painter.rect(
                bar_rect,
                egui::Rounding::same(2.0),
                color,
                egui::Stroke::NONE,
            );
        }
    }

    /// Barra de progreso con posiciones y seek.
    fn render_progress_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let duration = self
            .engine
            .as_ref()
            .map_or(Duration::ZERO, AudioEngine::duration);
        let position = self
            .engine
            .as_ref()
            .map_or(Duration::ZERO, AudioEngine::position);
        let total = duration.as_secs_f32().max(0.001);
        let mut fraction = (position.as_secs_f32() / total).clamp(0.0, 1.0);
        if let Some(drag) = self.seek_drag {
            fraction = drag;
        }

        let was_dragging = self.seek_drag.is_some();
        let slider = egui::Slider::new(&mut fraction, 0.0..=1.0)
            .show_value(false)
            .clamping(egui::SliderClamping::Always);
        // El slider usa un ancho fijo por defecto (`Spacing::slider_width`);
        // lo estiramos a todo el ancho, pero acotado a esta fila para que el
        // cambio de spacing no se propague al slider de volumen de los
        // controles (que se solaparía con los botones de transporte).
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().slider_width = ui.available_width();
                ui.add(slider)
            })
            .inner;

        if response.dragged() {
            self.seek_drag = Some(fraction);
        } else if was_dragging {
            if let (Some(drag), Some(engine)) = (self.seek_drag.take(), &mut self.engine) {
                if let Err(err) = engine.seek(Duration::from_secs_f32(drag * total)) {
                    self.status = err.to_string();
                }
            }
        }

        ui.horizontal(|ui| {
            let elapsed = format_duration(Duration::from_secs_f32(fraction * total));
            let total_str = if duration.is_zero() {
                "0:00".to_string()
            } else {
                format_duration(duration)
            };
            let mono = egui::RichText::new(&elapsed).monospace().size(12.0);
            ui.colored_label(p.text_dim, mono);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mono = egui::RichText::new(total_str).monospace().size(12.0);
                ui.colored_label(p.text_dim, mono);
            });
        });
    }

    /// Fila de botones de control y volumen.
    fn render_controls(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let state = self
            .engine
            .as_ref()
            .map_or(PlaybackState::Stopped, |e| e.state());

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let size = [46.0, 34.0];
            if ui
                .add_sized(size, transport_button("⏮"))
                .on_hover_text("Anterior")
                .clicked()
            {
                self.play_previous();
            }

            let (icon, tip) = match state {
                PlaybackState::Playing => ("⏸", "Pausa"),
                _ => ("▶", "Reproducir"),
            };
            let play_btn = egui::Button::new(
                egui::RichText::new(icon)
                    .size(16.0)
                    .color(p.background)
                    .family(icon_font()),
            )
            .fill(p.accent);
            if ui
                .add_sized([54.0, 34.0], play_btn)
                .on_hover_text(tip)
                .clicked()
            {
                self.toggle_play();
                ui.ctx().request_repaint();
            }

            if ui
                .add_sized(size, transport_button("⏹"))
                .on_hover_text("Detener")
                .clicked()
            {
                self.stop();
            }
            if ui
                .add_sized(size, transport_button("⏭"))
                .on_hover_text("Siguiente")
                .clicked()
            {
                self.play_next();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut volume = self.engine.as_ref().map_or(0.7, |e| e.volume());
                ui.colored_label(p.text_dim, "🔊");
                let slider = egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false);
                if ui.add(slider).changed() {
                    if let Some(engine) = &mut self.engine {
                        engine.set_volume(volume);
                    }
                    self.dirty = true;
                }
            });
        });
    }

    /// Panel inferior con la lista de reproducción.
    ///
    /// Es colapsable: cuando está contraída solo muestra una barra fina con
    /// el título y un chevron para volver a expandirla, ocupando mucho menos.
    fn render_playlist_panel(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let expanded = self.show_playlist;

        let mut panel = egui::TopBottomPanel::bottom("playlist")
            .resizable(expanded)
            .frame(
                egui::Frame::group(&ctx.style())
                    .fill(p.panel)
                    .inner_margin(egui::Margin::same(if expanded { 10.0 } else { 4.0 })),
            );
        if expanded {
            panel = panel.default_height(230.0);
        }

        panel.show(ctx, |ui| {
            // Cabecera con el título y el botón de colapsar/expandir.
            ui.horizontal(|ui| {
                ui.colored_label(
                    p.accent,
                    egui::RichText::new("Lista de reproducción").strong(),
                );
                ui.colored_label(
                    p.text_dim,
                    format!("· {} pistas", self.playlist.tracks().len()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (chevron, tip) = if expanded {
                        ("⏬", "Colapsar la lista de reproducción")
                    } else {
                        ("⏫", "Expandir la lista de reproducción")
                    };
                    if ui.button(chevron).on_hover_text(tip).clicked() {
                        self.toggle_playlist(ctx);
                    }
                });
            });

            if expanded {
                ui.add_space(4.0);
                self.render_playlist_toolbar(ui);
                ui.add_space(4.0);
                self.render_playlist_rows(ui);
            }
        });
    }

    /// Barra de herramientas de la playlist.
    fn render_playlist_toolbar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            if ui.button("+ Archivo").clicked() {
                self.pending = PendingAction::AddFiles;
                ui.ctx().request_repaint();
            }
            if ui.button("🗀 Carpeta").clicked() {
                self.pending = PendingAction::AddFolder;
                ui.ctx().request_repaint();
            }
            if ui.button("🗑 Limpiar").clicked() {
                self.stop();
                self.playlist.clear();
                self.dirty = true;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let shuffle_active = self.playlist.shuffle();
                if ui
                    .selectable_label(shuffle_active, "🔀")
                    .on_hover_text("Reproducción aleatoria")
                    .clicked()
                {
                    let next = !shuffle_active;
                    self.playlist.set_shuffle(next);
                    self.dirty = true;
                }
                let repeat = self.playlist.repeat();
                if ui
                    .button(repeat.label())
                    .on_hover_text("Cambiar modo de repetición")
                    .clicked()
                {
                    self.playlist.set_repeat(repeat.next());
                    self.dirty = true;
                }
            });
        });

        // Buscador.
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Buscar en la lista…")
                .desired_width(f32::INFINITY),
        );
        ui.label(
            egui::RichText::new(format!("{} pistas", self.playlist.len()))
                .color(p.text_dim)
                .size(11.0),
        );
    }

    /// Filas de la lista de reproducción.
    fn render_playlist_rows(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let filter = self.filter.trim().to_lowercase();
        let indices: Vec<usize> = (0..self.playlist.len())
            .filter(|&i| {
                filter.is_empty()
                    || self.playlist.tracks()[i]
                        .display()
                        .to_lowercase()
                        .contains(&filter)
            })
            .collect();

        let mut remove_target = None;
        let mut play_target = None;

        egui::ScrollArea::vertical()
            .id_salt("playlist_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (row, &index) in indices.iter().enumerate() {
                    let track = &self.playlist.tracks()[index];
                    let is_playing = self.playing_index == Some(index);
                    let is_selected = self.playlist.position() == Some(index);

                    ui.horizontal(|ui| {
                        let icon = if is_playing { "▶" } else { "" };
                        let text = format!(
                            "{:>3}  {}{}",
                            row + 1,
                            if icon.is_empty() { "" } else { icon },
                            track.display()
                        );
                        let color = if is_playing {
                            p.accent
                        } else if is_selected {
                            p.text
                        } else {
                            p.text_dim
                        };
                        let response = ui.add(
                            egui::Label::new(egui::RichText::new(text).color(color).monospace())
                                .selectable(false)
                                // Sin esto el `Label` usa `Sense::hover()` y nunca emite
                                // `clicked()`, por lo que hacer clic en un tema no
                                // reproduciría nada.
                                .sense(egui::Sense::click()),
                        );
                        let row_rect = response.rect.expand2(egui::vec2(0.0, 2.0));
                        let hovered = ui
                            .ctx()
                            .pointer_interact_pos()
                            .is_some_and(|pos| row_rect.contains(pos));

                        if ui
                            .ctx()
                            .pointer_interact_pos()
                            .is_some_and(|pos| row_rect.contains(pos))
                            && ui
                                .add_sized(
                                    [18.0, 16.0],
                                    egui::Button::new(
                                        egui::RichText::new("×").color(p.warning).size(13.0),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Quitar de la lista")
                                .clicked()
                        {
                            remove_target = Some(index);
                        }

                        if hovered && response.clicked() {
                            play_target = Some(index);
                        }
                    });
                }
            });

        if let Some(index) = remove_target {
            if self.playing_index == Some(index) {
                self.stop();
            }
            self.playlist.remove(index);
            if let Some(playing) = self.playing_index {
                self.playing_index = playing.checked_sub(1).filter(|_| playing > index);
            }
            self.dirty = true;
        }
        if let Some(index) = play_target {
            self.playlist.select(index);
            self.play_index(index);
            self.dirty = true;
        }
    }

    /// Abre un diálogo para añadir archivos de audio sueltos.
    fn open_files_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .add_filter(
                "Audio",
                &library::AUDIO_EXTENSIONS
                    .iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>(),
            )
            .pick_files();
        if let Some(files) = files {
            let mut added = 0;
            for path in files {
                match library::read_track(&path) {
                    Ok(track) => {
                        self.playlist.add(track);
                        added += 1;
                    }
                    Err(err) => self.status = err.to_string(),
                }
            }
            self.status = format!("{added} pista(s) añadida(s)");
            self.dirty = true;
        }
    }

    /// Abre un diálogo para añadir una carpeta completa (búsqueda recursiva).
    fn open_folder_dialog(&mut self) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        match library::scan_directory(&dir) {
            Ok(tracks) => {
                let count = tracks.len();
                self.playlist.extend(tracks);
                self.status = format!("{count} pista(s) escaneadas de {}", dir.display());
                self.dirty = true;
            }
            Err(err) => self.status = err.to_string(),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render(ctx);
    }
}

/// Familia de fuente usada por los iconos de transporte (▣ ⏮ ⏭ ⏸ ▶ ⏹).
///
/// Usa únicamente la fuente de iconos monocromos, lo que garantiza que todos
/// estos glifos se dibujen con la misma fuente y con métricas de fila idénticas:
/// los botones de transporte quedan perfectamente alineados. Sin esto, ▶
/// (U+25B6) también existe en NotoEmoji-Regular y la cadena por defecto de egui
/// comprueba esa fuente primero, por lo que el glifo de «play» se dibujaría con
/// métricas distintas que las de sus vecinos (⏮ ⏭ ⏸ son exclusivas de
/// emoji-icon-font), desalineándolos en vertical y haciendo que la altura del
/// botón salte al conmutar entre reproducir y pausa.
pub fn icon_font() -> egui::FontFamily {
    egui::FontFamily::Name("iconos-de-transporte".into())
}

/// Registra la familia de fuente dedicada a los iconos de transporte.
///
/// # Por qué existe una fuente dedicada
///
/// `FontDefinitions::default()` resuelve los símbolos con un orden de búsqueda
/// `Ubuntu-Light` → `NotoEmoji-Regular` → `emoji-icon-font`. ▶ (U+25B6) está en
/// `NotoEmoji-Regular` y también en `emoji-icon-font`, así que egui devuelve la
/// primera coincidencia. Como ambas fuentes tienen métricas distintas
/// (`row_height` de 1.36× frente a 1.00× el tamaño), los botones de transporte
/// quedaban a distintas alturas y se veían desalineados.
///
/// Fijar todos los glifos a una única fuente monocromática hace que su
/// comportamiento sea idéntico y la fila quede alineada.
///
/// # Por qué debe llamarse ANTES del primer `begin_pass`
///
/// `Context::set_fonts` **no** aplica el cambio de inmediato: lo guarda y lo
/// aplica al inicio del siguiente `begin_pass`. Por eso `App::new` la llama, no
/// `update`: si se llamara desde dentro de un pass, el primer frame se dibujaría
/// con las fuentes por defecto y egui paniquea con
/// "FontFamily::Name(..) is not bound to any fonts".
pub fn install_icon_fonts(ctx: &egui::Context) {
    let mut defs = egui::epaint::text::FontDefinitions::default();
    defs.families
        .insert(icon_font(), vec!["emoji-icon-font".to_string()]);
    ctx.set_fonts(defs);
}

/// Crea un botón de transporte con el glifo indicado.
fn transport_button(icon: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(icon).size(15.0).family(icon_font()))
}

/// Interpola linealmente entre dos colores.
fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    egui::Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r(), t),
        lerp(a.g(), b.g(), t),
        lerp(a.b(), b.b(), t),
        lerp(a.a(), b.a(), t),
    )
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_interpola_extremos() {
        let black = egui::Color32::BLACK;
        let white = egui::Color32::WHITE;
        assert_eq!(mix(black, white, 0.0), black);
        assert_eq!(mix(black, white, 1.0), white);
        let mid = mix(black, white, 0.5);
        assert_eq!(mid.r(), 128);
        assert_eq!(mid.g(), 128);
    }

    #[test]
    fn lerp_satura() {
        assert_eq!(lerp(0, 200, 2.0), 200);
        assert_eq!(lerp(200, 0, -1.0), 200);
    }
}

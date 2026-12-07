//! Gestión de la lista de reproducción.
//!
//! Contiene toda la lógica de reproducción (siguiente/anterior, aleatorio,
//! repetición) de forma aislada del motor de audio y de la interfaz, lo que
//! permite probarla exhaustivamente.

use std::path::PathBuf;
use std::time::Duration;

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

/// Una pista de audio con sus metadatos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    /// Ruta absoluta al archivo de audio.
    pub path: PathBuf,
    /// Título de la pista (o nombre de archivo si no hay etiqueta).
    pub title: String,
    /// Artista (o `"Artista desconocido"`).
    pub artist: String,
    /// Álbum (o cadena vacía).
    pub album: String,
    /// Duración de la pista.
    pub duration: Duration,
}

impl Track {
    /// Crea una pista a partir de una ruta, usando el nombre de archivo como
    /// título provisional. Los metadatos reales los aporta [`crate::library`].
    pub fn from_path(path: PathBuf) -> Self {
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        Self {
            path,
            title,
            artist: crate::library::UNKNOWN_ARTIST.to_string(),
            album: String::new(),
            duration: Duration::ZERO,
        }
    }

    /// Título formateado para mostrar: `Título — Artista`.
    pub fn display(&self) -> String {
        format!("{} — {}", self.title, self.artist)
    }
}

/// Modo de repetición de la playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RepeatMode {
    /// No repetir: al llegar al final se detiene.
    #[default]
    Off,
    /// Repetir toda la playlist en bucle.
    All,
    /// Repetir únicamente la pista actual.
    One,
}

impl RepeatMode {
    /// Avanza al siguiente modo (Off → All → One → Off).
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    /// Etiqueta para mostrar en la interfaz.
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Repetir: no",
            Self::All => "Repetir: todo",
            Self::One => "Repetir: una",
        }
    }
}

/// Lista de reproducción con soporte de aleatorio y repetición.
///
/// La posición actual es un índice directo dentro de [`Playlist::tracks`].
/// Cuando el modo aleatorio está activo se mantiene una permutación de
/// índices y un puntero sobre ella.
#[derive(Debug, Clone)]
pub struct Playlist {
    tracks: Vec<Track>,
    /// Posición actual (índice dentro de `tracks`).
    position: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    /// Permutación de índices usada cuando `shuffle` está activo.
    shuffle_order: Vec<usize>,
    /// Posición del puntero dentro de `shuffle_order`.
    shuffle_cursor: usize,
}

impl Default for Playlist {
    fn default() -> Self {
        Self::new()
    }
}

impl Playlist {
    /// Crea una playlist vacía.
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            position: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            shuffle_order: Vec::new(),
            shuffle_cursor: 0,
        }
    }

    /// Número de pistas.
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    /// `true` si no hay pistas.
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// Referencia a todas las pistas en orden.
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// Pista en la posición `index`, si existe.
    pub fn get(&self, index: usize) -> Option<&Track> {
        self.tracks.get(index)
    }

    /// Índice de la pista actualmente seleccionada.
    pub fn position(&self) -> Option<usize> {
        self.position
    }

    /// Pista actualmente seleccionada.
    pub fn current(&self) -> Option<&Track> {
        self.position.and_then(|i| self.tracks.get(i))
    }

    /// Añade una pista al final.
    pub fn add(&mut self, track: Track) {
        self.tracks.push(track);
        if self.shuffle {
            self.shuffle_order.push(self.tracks.len() - 1);
        }
    }

    /// Añade varias pistas al final.
    pub fn extend<I: IntoIterator<Item = Track>>(&mut self, tracks: I) {
        for track in tracks {
            self.add(track);
        }
    }

    /// Elimina la pista en `index`. Ajusta la posición actual si es necesario.
    pub fn remove(&mut self, index: usize) -> Option<Track> {
        if index >= self.tracks.len() {
            return None;
        }
        let removed = self.tracks.remove(index);

        // Ajustar la posición actual tras el borrado.
        if let Some(pos) = self.position {
            if pos == index {
                // Se quitó la pista en reproducción: pasar a la siguiente
                // o parar si no queda ninguna.
                self.position = if self.tracks.is_empty() {
                    None
                } else {
                    Some(pos.min(self.tracks.len() - 1))
                };
            } else if pos > index {
                self.position = Some(pos - 1);
            }
        }

        if self.shuffle {
            self.shuffle_order.retain(|&i| i != index);
            self.shuffle_order.iter_mut().for_each(|i| {
                if *i > index {
                    *i -= 1;
                }
            });
            self.shuffle_cursor = self
                .shuffle_cursor
                .min(self.shuffle_order.len().saturating_sub(1));
        }

        Some(removed)
    }

    /// Vacía la playlist por completo.
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.position = None;
        self.shuffle_order.clear();
        self.shuffle_cursor = 0;
    }

    /// Intercambia la pista `from` con la `to`.
    pub fn swap(&mut self, from: usize, to: usize) {
        if from != to && from < self.tracks.len() && to < self.tracks.len() {
            self.tracks.swap(from, to);
            // Mantener coherencia de la posición con la permutación de shuffle.
            if let Some(pos) = self.position {
                if pos == from {
                    self.position = Some(to);
                } else if pos == to {
                    self.position = Some(from);
                }
            }
        }
    }

    /// Reproduce la pista `index`, convirtiéndola en la posición actual.
    pub fn select(&mut self, index: usize) -> Option<&Track> {
        if index >= self.tracks.len() {
            return None;
        }
        self.position = Some(index);
        if self.shuffle {
            self.rebuild_shuffle_order();
            // La pista seleccionada queda de primero en la permutación.
            self.shuffle_cursor = 0;
        }
        self.tracks.get(index)
    }

    /// Índice (en `tracks`) de la pista que sigue, actualizando la posición.
    ///
    /// Devuelve `None` si no hay más pistas (según el modo de repetición).
    pub fn next_track(&mut self) -> Option<usize> {
        if self.tracks.is_empty() {
            return None;
        }
        if self.repeat == RepeatMode::One {
            return self.position;
        }
        if self.shuffle {
            if self.shuffle_order.is_empty() {
                return None;
            }
            self.shuffle_cursor += 1;
            if self.shuffle_cursor >= self.shuffle_order.len() {
                if self.repeat == RepeatMode::All {
                    self.reshuffle();
                    // La pista actual queda de primero: empezar por la siguiente.
                    self.shuffle_cursor = 1 % self.shuffle_order.len();
                } else {
                    self.shuffle_cursor = self.shuffle_order.len() - 1;
                    return None;
                }
            }
            let idx = self.shuffle_order[self.shuffle_cursor];
            self.position = Some(idx);
            Some(idx)
        } else {
            let next = match self.position {
                Some(p) if p + 1 < self.tracks.len() => p + 1,
                // Sin selección previa: empezar por la primera pista.
                None => 0,
                // En la última pista: volver al inicio solo con repetición activa.
                _ if self.repeat == RepeatMode::All => 0,
                _ => return None,
            };
            self.position = Some(next);
            Some(next)
        }
    }

    /// Índice (en `tracks`) de la pista anterior, actualizando la posición.
    pub fn previous_track(&mut self) -> Option<usize> {
        if self.tracks.is_empty() {
            return None;
        }
        if self.repeat == RepeatMode::One {
            return self.position;
        }
        let current = self.position.unwrap_or(1);
        if self.shuffle {
            if self.shuffle_order.is_empty() {
                return None;
            }
            if current == 0 {
                self.shuffle_cursor = 0;
                let idx = self.shuffle_order[0];
                self.position = Some(idx);
                return Some(idx);
            }
            self.shuffle_cursor = self.shuffle_cursor.saturating_sub(1);
            let idx = self.shuffle_order[self.shuffle_cursor.min(self.shuffle_order.len() - 1)];
            self.position = Some(idx);
            Some(idx)
        } else if current == 0 {
            if self.repeat == RepeatMode::All {
                let last = self.tracks.len() - 1;
                self.position = Some(last);
                Some(last)
            } else {
                None
            }
        } else {
            let prev = current - 1;
            self.position = Some(prev);
            Some(prev)
        }
    }

    /// Activa o desactiva el modo aleatorio.
    pub fn set_shuffle(&mut self, shuffle: bool) {
        if self.shuffle == shuffle {
            return;
        }
        self.shuffle = shuffle;
        if shuffle {
            self.rebuild_shuffle_order();
        } else {
            self.shuffle_order.clear();
            self.shuffle_cursor = 0;
        }
    }

    /// `true` si el modo aleatorio está activo.
    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Cambia el modo de repetición.
    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    /// Modo de repetición actual.
    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    /// Restablece la posición actual a `None` (parada).
    pub fn stop(&mut self) {
        self.position = None;
        self.shuffle_cursor = 0;
    }

    /// Reconstruye la permutación aleatoria a partir de la posición actual.
    fn rebuild_shuffle_order(&mut self) {
        let mut order: Vec<usize> = (0..self.tracks.len()).collect();
        // La pista actual (si la hay) queda de primero.
        if let Some(pos) = self.position {
            order.remove(pos);
            order.insert(0, pos);
        }
        order[1..].shuffle(&mut rand::thread_rng());
        self.shuffle_order = order;
        self.shuffle_cursor = 0;
    }

    /// Vuelve a barajar todas las pistas (mantiene la actual de primero).
    fn reshuffle(&mut self) {
        self.rebuild_shuffle_order();
    }
}

/// Formatea una duración como `m:ss` (u `h:mm:ss` si supera una hora).
pub fn format_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(name: &str) -> Track {
        Track {
            path: PathBuf::from(format!("/music/{name}.mp3")),
            title: name.to_string(),
            artist: "Artista".to_string(),
            album: "Álbum".to_string(),
            duration: Duration::from_secs(180),
        }
    }

    fn playlist_with(n: usize) -> Playlist {
        let mut pl = Playlist::new();
        for i in 0..n {
            pl.add(track(&format!("pista{i}")));
        }
        pl
    }

    #[test]
    fn nueva_playlist_vacia() {
        let pl = Playlist::new();
        assert_eq!(pl.len(), 0);
        assert!(pl.is_empty());
        assert_eq!(pl.position(), None);
        assert_eq!(pl.current(), None);
    }

    #[test]
    fn add_y_extend_aumentan_len() {
        let mut pl = Playlist::new();
        pl.add(track("a"));
        pl.extend([track("b"), track("c")]);
        assert_eq!(pl.len(), 3);
        assert_eq!(pl.get(2).unwrap().title, "c");
    }

    #[test]
    fn select_fija_la_posicion_actual() {
        let mut pl = playlist_with(3);
        assert!(pl.select(10).is_none());
        assert!(pl.select(1).is_some());
        assert_eq!(pl.position(), Some(1));
        assert_eq!(pl.current().unwrap().title, "pista1");
    }

    #[test]
    fn remove_fuera_de_rango_no_hace_nada() {
        let mut pl = playlist_with(2);
        assert!(pl.remove(9).is_none());
        assert_eq!(pl.len(), 2);
    }

    #[test]
    fn remove_ajusta_posicion_actual() {
        let mut pl = playlist_with(3);
        pl.select(2);
        pl.remove(0);
        // La posición 2 pasa a ser 1 tras borrar delante.
        assert_eq!(pl.position(), Some(1));
        assert_eq!(pl.current().unwrap().title, "pista2");

        pl.remove(1); // se elimina la pista en reproducción (pista2)
                      // Queda solo pista1 y la posición se ajusta hacia atrás.
        assert_eq!(pl.current().unwrap().title, "pista1");
        assert_eq!(pl.len(), 1);
    }

    #[test]
    fn remove_ultima_pista_en_reproduccion_para() {
        let mut pl = playlist_with(2);
        pl.select(1);
        pl.remove(1);
        assert_eq!(pl.position(), Some(0));
        pl.remove(0);
        assert_eq!(pl.position(), None);
        assert!(pl.is_empty());
    }

    #[test]
    fn next_recorre_en_orden_sin_repeat() {
        let mut pl = playlist_with(3);
        // Sin selección previa: empieza por la primera pista.
        assert_eq!(pl.next_track(), Some(0));
        assert_eq!(pl.next_track(), Some(1));
        assert_eq!(pl.next_track(), Some(2));
        assert_eq!(pl.next_track(), None); // se detiene al final
        assert_eq!(pl.position(), Some(2));
    }

    #[test]
    fn next_y_previous_funcionan_tras_stop() {
        // Regression: `stop` limpia la posición y antes los botones ⏮/⏭
        // no hacían nada hasta volver a seleccionar una pista.
        let mut pl = playlist_with(3);
        pl.select(2);
        pl.stop();
        assert_eq!(pl.position(), None);
        assert_eq!(
            pl.next_track(),
            Some(0),
            "⏭ tras Detener debe empezar por la primera"
        );
        assert_eq!(pl.next_track(), Some(1));

        let mut pl = playlist_with(3);
        pl.select(1);
        pl.stop();
        assert_eq!(
            pl.previous_track(),
            Some(0),
            "⏮ tras Detener debe empezar por la primera"
        );
    }

    #[test]
    fn next_y_previous_avanzan_despues_de_reproducir() {
        // Flujo real de la GUI: play_index sincroniza la posición con select.
        let mut pl = playlist_with(3);
        let reproducir = |pl: &mut Playlist, index: usize| {
            if pl.position() != Some(index) {
                pl.select(index);
            }
        };

        reproducir(&mut pl, 1);
        assert_eq!(
            pl.next_track(),
            Some(2),
            "⏭ debe avanzarse desde la pista reproducida"
        );
        assert_eq!(
            pl.previous_track(),
            Some(1),
            "⏮ debe retroceder a la anterior"
        );
        reproducir(&mut pl, 2);
        assert_eq!(pl.previous_track(), Some(1), "⏮ desde la pista reproducida");
        assert_eq!(pl.next_track(), Some(2));
    }

    #[test]
    fn next_con_repeat_all_da_vuelta_al_inicio() {
        let mut pl = playlist_with(3);
        pl.set_repeat(RepeatMode::All);
        pl.select(2);
        assert_eq!(pl.next_track(), Some(0));
    }

    #[test]
    fn next_con_repeat_one_misma_pista() {
        let mut pl = playlist_with(3);
        pl.set_repeat(RepeatMode::One);
        pl.select(1);
        assert_eq!(pl.next_track(), Some(1));
        assert_eq!(pl.next_track(), Some(1));
    }

    #[test]
    fn previous_recorre_hacia_atras() {
        let mut pl = playlist_with(3);
        pl.select(2);
        assert_eq!(pl.previous_track(), Some(1));
        assert_eq!(pl.previous_track(), Some(0));
        assert_eq!(pl.previous_track(), None);
    }

    #[test]
    fn previous_con_repeat_all_va_al_final() {
        let mut pl = playlist_with(3);
        pl.set_repeat(RepeatMode::All);
        pl.select(0);
        assert_eq!(pl.previous_track(), Some(2));
    }

    #[test]
    fn previous_con_repeat_one_misma_pista() {
        let mut pl = playlist_with(2);
        pl.set_repeat(RepeatMode::One);
        pl.select(1);
        assert_eq!(pl.previous_track(), Some(1));
    }

    #[test]
    fn next_en_playlist_vacia_devuelve_none() {
        let mut pl = Playlist::new();
        assert_eq!(pl.next_track(), None);
        assert_eq!(pl.previous_track(), None);
    }

    #[test]
    fn shuffle_mantiene_el_mismo_conjunto_de_pistas() {
        let mut pl = playlist_with(8);
        pl.set_shuffle(true);
        pl.select(0);

        let original: Vec<String> = pl.tracks().iter().map(|t| t.title.clone()).collect();

        // Recorrer toda la playlist en modo aleatorio.
        let mut visited = vec![pl.position().unwrap()];
        while let Some(i) = pl.next_track() {
            visited.push(i);
            if visited.len() > 20 {
                break; // protección anti-bucle
            }
        }

        let mut titles: Vec<String> = visited
            .iter()
            .map(|&i| pl.tracks()[i].title.clone())
            .collect();
        titles.sort();
        let mut expected = original;
        expected.sort();
        assert_eq!(titles, expected);
    }

    #[test]
    fn shuffle_no_repite_pistas_hasta_acabar() {
        let mut pl = playlist_with(6);
        pl.set_shuffle(true);
        pl.select(0);
        let mut seen = std::collections::HashSet::new();
        seen.insert(pl.position().unwrap()); // la pista actual ya suena
        while let Some(i) = pl.next_track() {
            assert!(seen.insert(i), "pista repetida antes de acabar");
        }
        assert_eq!(seen.len(), 6);
    }

    #[test]
    fn remove_con_shuffle_mantiene_coherencia() {
        let mut pl = playlist_with(5);
        pl.set_shuffle(true);
        pl.select(0);
        pl.remove(2);
        pl.select(0);
        let mut seen = std::collections::HashSet::new();
        seen.insert(pl.position().unwrap()); // la pista actual ya suena
        while let Some(i) = pl.next_track() {
            assert!(seen.insert(i));
            assert!(i < 4);
        }
        assert_eq!(seen.len(), 4);
    }

    #[test]
    fn swap_intercambia_pistas() {
        let mut pl = playlist_with(3);
        pl.swap(0, 2);
        assert_eq!(pl.get(0).unwrap().title, "pista2");
        assert_eq!(pl.get(2).unwrap().title, "pista0");
        // Intercambio inválido: no debe panear ni cambiar nada.
        pl.swap(0, 9);
        assert_eq!(pl.get(0).unwrap().title, "pista2");
    }

    #[test]
    fn clear_vacia_todo() {
        let mut pl = playlist_with(3);
        pl.set_shuffle(true);
        pl.select(1);
        pl.clear();
        assert!(pl.is_empty());
        assert_eq!(pl.position(), None);
    }

    #[test]
    fn repeat_mode_cicla() {
        assert_eq!(RepeatMode::Off.next(), RepeatMode::All);
        assert_eq!(RepeatMode::All.next(), RepeatMode::One);
        assert_eq!(RepeatMode::One.next(), RepeatMode::Off);
    }

    #[test]
    fn format_duration_correcto() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
        assert_eq!(format_duration(Duration::from_secs(3599)), "59:59");
        assert_eq!(format_duration(Duration::from_secs(3661)), "1:01:01");
    }

    #[test]
    fn track_from_path_usa_nombre_de_archivo() {
        let t = Track::from_path(PathBuf::from("/music/cancion.flac"));
        assert_eq!(t.title, "cancion");
        assert_eq!(t.artist, crate::library::UNKNOWN_ARTIST);
    }
}

//! Biblioteca de audio: escaneo de directorios y lectura de metadatos.

use std::path::Path;

use lofty::{Accessor, AudioFile, TaggedFileExt};

use crate::playlist::Track;
use crate::{PlayerError, Result};

/// Valor usado cuando una pista no tiene artista en sus etiquetas.
pub const UNKNOWN_ARTIST: &str = "Artista desconocido";

/// Extensiones de archivo reconocidas como audio.
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "oga", "wav", "m4a", "opus", "aac"];

/// Devuelve `true` si la extensión del archivo es de audio conocida.
pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Lee los metadatos de un archivo de audio y devuelve una [`Track`].
///
/// Si la lectura de etiquetas falla (archivo sin tags o etiqueta corrupta)
/// se devuelve igualmente una pista con el nombre de archivo como título.
///
/// # Errors
///
/// Devuelve error solo si el archivo no se puede abrir o su contenido no es
/// audio reconocible.
pub fn read_track(path: &Path) -> Result<Track> {
    let mut track = Track::from_path(path.to_path_buf());

    // Duración: la proporciona lofty si el archivo es reconocible.
    let tagged = lofty::read_from_path(path).map_err(|_| PlayerError::UnsupportedFormat {
        path: path.to_path_buf(),
    })?;

    track.duration = tagged.properties().duration();

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        let title = tag.title().filter(|s| !s.trim().is_empty());
        let artist = tag.artist().filter(|s| !s.trim().is_empty());
        let album = tag.album().filter(|s| !s.trim().is_empty());
        if let Some(title) = title {
            track.title = title.to_string();
        }
        if let Some(artist) = artist {
            track.artist = artist.to_string();
        }
        if let Some(album) = album {
            track.album = album.to_string();
        }
    }

    Ok(track)
}

/// Escanea recursivamente `dir` en busca de archivos de audio.
///
/// Los archivos que no se puedan leer se ignoran silenciosamente (por
/// ejemplo permisos denegados), de modo que un solo archivo problemático
/// no impide escanear el resto. El resultado se ordena por ruta.
///
/// # Errors
///
/// Devuelve error si el directorio no existe o no se puede leer.
pub fn scan_directory(dir: &Path) -> Result<Vec<Track>> {
    if !dir.is_dir() {
        return Err(PlayerError::FileOpen {
            path: dir.to_path_buf(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "no es un directorio"),
        });
    }

    let mut tracks = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                // Saltar directorios ocultos.
                let visible = !entry.file_name().to_string_lossy().starts_with('.');
                if visible {
                    stack.push(path);
                }
            } else if is_audio_file(&path) {
                if let Ok(track) = read_track(&path) {
                    tracks.push(track);
                }
            }
        }
    }

    tracks.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(tracks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Genera un WAV PCM 16-bit válido y mínimo para poder probar el escaneo.
    fn write_wav(path: &Path, samples: u32) {
        let data_len = samples * 2; // mono, 16 bits
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes()); // tamaño del fmt
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&44_100u32.to_le_bytes()); // sample rate
        bytes.extend_from_slice(&88_200u32.to_le_bytes()); // byte rate
        bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
        bytes.extend_from_slice(&16u16.to_le_bytes()); // bits
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(std::iter::repeat_n(0u8, data_len as usize));
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn detecta_extensiones_de_audio() {
        assert!(is_audio_file(Path::new("cancion.mp3")));
        assert!(is_audio_file(Path::new("CANCION.MP3")));
        assert!(is_audio_file(Path::new("audio.flac")));
        assert!(is_audio_file(Path::new("sonido.wav")));
        assert!(!is_audio_file(Path::new("notas.txt")));
        assert!(!is_audio_file(Path::new("imagen.png")));
        assert!(!is_audio_file(Path::new("sin_extension")));
    }

    #[test]
    fn scan_encuentra_archivos_de_audio_recursivamente() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"), 4410); // 0.1 s
        write_wav(&dir.path().join("b.wav"), 4410);
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        write_wav(&dir.path().join("sub").join("c.wav"), 4410);
        std::fs::write(dir.path().join("notas.txt"), "ignórame").unwrap();

        let tracks = scan_directory(dir.path()).unwrap();
        assert_eq!(tracks.len(), 3);
        // Ordenadas por ruta.
        assert!(tracks[0].path.ends_with("a.wav"));
        assert!(tracks[2].path.ends_with("c.wav"));
    }

    #[test]
    fn scan_sin_directorio_falla() {
        let err = scan_directory(Path::new("/no/existe/jamas")).unwrap_err();
        assert!(matches!(err, PlayerError::FileOpen { .. }));
    }

    #[test]
    fn scan_directorio_vacio() {
        let dir = tempfile::tempdir().unwrap();
        let tracks = scan_directory(dir.path()).unwrap();
        assert!(tracks.is_empty());
    }

    #[test]
    fn read_track_de_wav_sin_etiquetas_usa_nombre_de_archivo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mi_cancion.wav");
        write_wav(&path, 44_100); // 1 segundo
        let track = read_track(&path).unwrap();
        assert_eq!(track.title, "mi_cancion");
        assert_eq!(track.artist, UNKNOWN_ARTIST);
        // La duración leída debe rondar el segundo.
        assert!(
            track.duration >= Duration::from_millis(900)
                && track.duration <= Duration::from_millis(1100),
            "duración inesperada: {:?}",
            track.duration
        );
    }

    #[test]
    fn read_track_archivo_que_no_es_audio_falla() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("falso.mp3");
        std::fs::write(&path, b"esto no es mp3").unwrap();
        let err = read_track(&path).unwrap_err();
        assert!(matches!(err, PlayerError::UnsupportedFormat { .. }));
    }
}

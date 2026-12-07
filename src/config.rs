//! Persistencia de configuración y playlist.
//!
//! La configuración se guarda en el directorio de configuración estándar del
//! sistema (`~/.config/...` en Linux) junto con los skins personalizados.

use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::playlist::{RepeatMode, Track};
use crate::{PlayerError, Result};

/// Nombre del archivo de configuración dentro del directorio de datos.
pub const CONFIG_FILE: &str = "config.json";
/// Subdirectorio (relativo al directorio de datos) donde viven los skins
/// personalizados del usuario.
pub const SKINS_DIR: &str = "skins";

/// Estado persistente de la aplicación.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    /// Nombre del skin seleccionado.
    pub skin: String,
    /// Volumen guardado (0.0 a 1.0).
    pub volume: f32,
    /// Modo de repetición.
    pub repeat: RepeatMode,
    /// Modo aleatorio.
    pub shuffle: bool,
    /// Si la lista de reproducción está visible (panel inferior).
    #[serde(default = "default_show_playlist")]
    pub show_playlist: bool,
    /// Si la aplicación arranca en modo minimalista (una sola barra).
    #[serde(default)]
    pub minimal_mode: bool,
    /// Playlist guardada entre sesiones.
    pub tracks: Vec<Track>,
}

/// Valor por defecto de `show_playlist`: la lista se muestra al arrancar.
fn default_show_playlist() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            skin: "Midnight".to_string(),
            volume: 0.7,
            repeat: RepeatMode::Off,
            shuffle: false,
            show_playlist: true,
            minimal_mode: false,
            tracks: Vec::new(),
        }
    }
}

/// Resuelve los directorios de datos de la aplicación.
///
/// # Errors
///
/// Devuelve error si el sistema no tiene un directorio de configuración
/// determinable.
pub fn data_dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("", "", "winamp-player").ok_or_else(|| {
        PlayerError::Config("no se pudo determinar el directorio de datos".into())
    })?;
    Ok(dirs.data_dir().to_path_buf())
}

/// Ruta del archivo de configuración.
pub fn config_path() -> Result<PathBuf> {
    Ok(data_dir()?.join(CONFIG_FILE))
}

/// Ruta del directorio de skins personalizados.
pub fn user_skins_dir() -> Result<PathBuf> {
    Ok(data_dir()?.join(SKINS_DIR))
}

/// Carga la configuración desde `path`; si no existe, devuelve los
/// valores por defecto.
///
/// # Errors
///
/// Devuelve error si el archivo existe pero no se puede leer o parsear.
pub fn load(path: &Path) -> Result<AppConfig> {
    if !path.exists() {
        return Ok(AppConfig::default());
    }
    let text = fs::read_to_string(path)
        .map_err(|e| PlayerError::Config(format!("no se pudo leer {}: {e}", path.display())))?;
    let config: AppConfig = serde_json::from_str(&text)
        .map_err(|e| PlayerError::Config(format!("configuración corrupta: {e}")))?;
    // Sanear valores por si el archivo fue editado a mano.
    let mut config = config;
    config.volume = config.volume.clamp(0.0, 1.0);
    Ok(config)
}

/// Guarda la configuración en `path`, creando los directorios padre.
///
/// # Errors
///
/// Devuelve error si no se pueden crear los directorios o escribir el archivo.
pub fn save(path: &Path, config: &AppConfig) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            PlayerError::Config(format!("no se pudo crear {}: {e}", parent.display()))
        })?;
    }
    let text = serde_json::to_string_pretty(config)
        .map_err(|e| PlayerError::Config(format!("no se pudo serializar: {e}")))?;
    fs::write(path, text)
        .map_err(|e| PlayerError::Config(format!("no se pudo escribir {}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_completo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");

        let mut config = AppConfig {
            skin: "Neon".to_string(),
            volume: 0.42,
            repeat: RepeatMode::All,
            shuffle: true,
            ..Default::default()
        };
        config.tracks.push(Track {
            path: PathBuf::from("/m/a.mp3"),
            title: "A".into(),
            artist: "X".into(),
            album: "Y".into(),
            duration: std::time::Duration::from_secs(10),
        });

        save(&path, &config).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.skin, "Neon");
        assert_eq!(loaded.volume, 0.42);
        assert_eq!(loaded.repeat, RepeatMode::All);
        assert!(loaded.shuffle);
        assert_eq!(loaded.tracks.len(), 1);
        assert_eq!(loaded.tracks[0].title, "A");
    }

    #[test]
    fn cargar_inexistente_da_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("no-existe.json");
        let config = load(&path).unwrap();
        assert_eq!(config, AppConfig::default());
    }

    #[test]
    fn cargar_corrupto_falla() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, "{json roto").unwrap();
        assert!(load(&path).is_err());
    }

    #[test]
    fn volumen_fuera_de_rango_se_sanea() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(
            &path,
            r#"{
                "skin": "Midnight",
                "volume": 5.0,
                "repeat": "Off",
                "shuffle": false,
                "tracks": []
            }"#,
        )
        .unwrap();
        let config = load(&path).unwrap();
        assert_eq!(config.volume, 1.0);
        // Los campos nuevos no están en el JSON antiguo: deben usar el valor por defecto.
        assert!(config.show_playlist);
        assert!(!config.minimal_mode);
    }

    #[test]
    fn mostrar_playlist_se_guarda_y_carga() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let config = AppConfig {
            show_playlist: false,
            ..Default::default()
        };
        save(&path, &config).unwrap();
        let loaded = load(&path).unwrap();
        assert!(!loaded.show_playlist);
    }

    #[test]
    fn modo_minimalista_se_guarda_y_carga() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let config = AppConfig {
            minimal_mode: true,
            ..Default::default()
        };
        save(&path, &config).unwrap();
        let loaded = load(&path).unwrap();
        assert!(loaded.minimal_mode);
    }

    #[test]
    fn save_crea_directorios_padre() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a").join("b").join("config.json");
        save(&path, &AppConfig::default()).unwrap();
        assert!(path.exists());
    }
}

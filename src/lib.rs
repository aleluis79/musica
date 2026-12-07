//! # Winamp Player
//!
//! Reproductor de música inspirado en el clásico Winamp, moderno y skinnable.
//!
//! El proyecto separa la lógica de negocio (reproductor, playlist, skins,
//! biblioteca) de la interfaz gráfica (`app`), de modo que toda la lógica
//! puede probarse sin necesidad de audio ni pantalla.
//!
//! ## Módulos
//! - [`playlist`]: gestión de la lista de reproducción (orden, shuffle, repeat).
//! - [`decoder`]: decodificación de audio propia sobre `symphonia` 0.6.
//! - [`audio`]: motor de reproducción sobre `rodio`.
//! - [`library`]: escaneo de directorios y lectura de metadatos (`lofty`).
//! - [`skin`]: sistema de skins basados en JSON.
//! - [`config`]: persistencia de configuración y playlist.
//! - [`app`]: interfaz gráfica con `egui`/`eframe`.

pub mod app;
pub mod audio;
pub mod config;
pub mod decoder;
pub mod library;
pub mod playlist;
pub mod skin;

/// Errores de la aplicación.
#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    /// No se pudo abrir un archivo.
    #[error("no se pudo abrir el archivo `{path}`: {source}")]
    FileOpen {
        /// Ruta del archivo problemático.
        path: std::path::PathBuf,
        /// Error subyacente de E/S.
        source: std::io::Error,
    },
    /// Formato de audio no soportado o archivo corrupto.
    #[error("formato de audio no soportado o inválido: `{path}`")]
    UnsupportedFormat {
        /// Ruta del archivo problemático.
        path: std::path::PathBuf,
    },
    /// Error del subsistema de audio.
    #[error("error de audio: {0}")]
    Audio(String),
    /// Error de lectura/validación de un skin.
    #[error("skin inválido: {0}")]
    Skin(String),
    /// Error al escribir o leer la configuración.
    #[error("error de configuración: {0}")]
    Config(String),
}

/// Resultado especializado de la aplicación.
pub type Result<T> = std::result::Result<T, PlayerError>;

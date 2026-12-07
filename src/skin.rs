//! Sistema de skins.
//!
//! Un skin es un archivo JSON que define la paleta de colores y el radio de
//! esquinas de la interfaz. Se incluyen skins de fábrica (embebidos en el
//! binario con `include_str!`) y se admiten skins personalizados cargados
//! desde el directorio de configuración del usuario.

use std::collections::BTreeMap;
use std::path::Path;

use egui::Color32;
use serde::{Deserialize, Serialize};

use crate::{PlayerError, Result};

/// Skin embebido de fábrica: verde clásico sobre negro, el más parecido a
/// Winamp 2.
const SKIN_MIDNIGHT: &str = include_str!("../skins/midnight.json");
/// Skin oscuro con acentos morados y rosas, estilo neón.
const SKIN_NEON: &str = include_str!("../skins/neon.json");
/// Skin cálido con tonos atardecer.
const SKIN_SUNSET: &str = include_str!("../skins/sunset.json");
/// Skin claro minimalista.
const SKIN_ARCTIC: &str = include_str!("../skins/arctic.json");

/// Definición de un skin serializable a JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    /// Nombre visible del skin.
    pub name: String,
    /// Color de fondo principal (hex `#rrggbb`).
    pub background: String,
    /// Color de paneles y barras de herramientas.
    pub panel: String,
    /// Color de superficies elevatedas (filas de lista, controles).
    pub surface: String,
    /// Color de acento principal (selección, barra de progreso, botones).
    pub accent: String,
    /// Color de acento secundario (degradados del visualizador).
    pub accent_secondary: String,
    /// Color del texto principal.
    pub text: String,
    /// Color del texto secundario/apagado.
    pub text_dim: String,
    /// Color del fondo de la barra de progreso.
    pub progress_bg: String,
    /// Color de advertencia/error.
    pub warning: String,
    /// Radio de esquinas de los elementos (en puntos).
    #[serde(default = "default_corner_radius")]
    pub corner_radius: f32,
}

fn default_corner_radius() -> f32 {
    8.0
}

/// Paleta de colores lista para usar en la interfaz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Fondo principal.
    pub background: Color32,
    /// Paneles.
    pub panel: Color32,
    /// Superficies.
    pub surface: Color32,
    /// Acento principal.
    pub accent: Color32,
    /// Acento secundario.
    pub accent_secondary: Color32,
    /// Texto principal.
    pub text: Color32,
    /// Texto apagado.
    pub text_dim: Color32,
    /// Fondo de progreso.
    pub progress_bg: Color32,
    /// Advertencia.
    pub warning: Color32,
    /// Radio de esquinas.
    pub corner_radius: f32,
}

impl Skin {
    /// Valida que el skin tenga un nombre no vacío y colores hex válidos.
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(PlayerError::Skin("el skin no tiene nombre".into()));
        }
        for (field, value) in self.color_fields() {
            if !is_valid_hex(value) {
                return Err(PlayerError::Skin(format!(
                    "campo `{field}` con color hex inválido: `{value}`"
                )));
            }
        }
        if !self.corner_radius.is_finite() || self.corner_radius < 0.0 {
            return Err(PlayerError::Skin(format!(
                "corner_radius inválido: {}",
                self.corner_radius
            )));
        }
        Ok(())
    }

    /// Convierte el skin en una paleta de colores `egui`.
    ///
    /// # Errors
    ///
    /// Devuelve error si algún color no es un hex válido (aunque
    /// [`Skin::validate`] ya lo comprueba antes).
    pub fn to_palette(&self) -> Result<Palette> {
        Ok(Palette {
            background: parse_hex(&self.background)?,
            panel: parse_hex(&self.panel)?,
            surface: parse_hex(&self.surface)?,
            accent: parse_hex(&self.accent)?,
            accent_secondary: parse_hex(&self.accent_secondary)?,
            text: parse_hex(&self.text)?,
            text_dim: parse_hex(&self.text_dim)?,
            progress_bg: parse_hex(&self.progress_bg)?,
            warning: parse_hex(&self.warning)?,
            corner_radius: self.corner_radius,
        })
    }

    /// Deserializa un skin desde una cadena JSON.
    pub fn from_json(json: &str) -> Result<Self> {
        let skin: Self =
            serde_json::from_str(json).map_err(|e| PlayerError::Skin(e.to_string()))?;
        skin.validate()?;
        Ok(skin)
    }

    /// Pares (nombre de campo, valor) de todos los colores del skin.
    fn color_fields(&self) -> [(&'static str, &str); 9] {
        [
            ("background", &self.background),
            ("panel", &self.panel),
            ("surface", &self.surface),
            ("accent", &self.accent),
            ("accent_secondary", &self.accent_secondary),
            ("text", &self.text),
            ("text_dim", &self.text_dim),
            ("progress_bg", &self.progress_bg),
            ("warning", &self.warning),
        ]
    }
}

/// Comprueba que una cadena sea un color hex `#rrggbb`.
fn is_valid_hex(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Convierte `#rrggbb` en un [`Color32`].
fn parse_hex(value: &str) -> Result<Color32> {
    if !is_valid_hex(value) {
        return Err(PlayerError::Skin(format!("color hex inválido: `{value}`")));
    }
    Color32::from_hex(value)
        .map_err(|_| PlayerError::Skin(format!("color hex inválido: `{value}`")))
}

/// Gestiona los skins disponibles y el skin activo.
#[derive(Debug)]
pub struct SkinManager {
    /// Skins disponibles indexados por nombre normalizado (minúsculas).
    skins: BTreeMap<String, Skin>,
    /// Nombre (normalizado) del skin activo.
    current: String,
}

impl Default for SkinManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SkinManager {
    /// Crea un gestor con los skins de fábrica incluidos.
    pub fn new() -> Self {
        let mut skins = BTreeMap::new();
        for json in [SKIN_MIDNIGHT, SKIN_NEON, SKIN_SUNSET, SKIN_ARCTIC] {
            match Skin::from_json(json) {
                Ok(skin) => {
                    skins.insert(skin.name.to_lowercase(), skin);
                }
                Err(err) => {
                    // Un skin de fábrica roto no debe impedir arrancar.
                    eprintln!("skin de fábrica inválido: {err}");
                }
            }
        }
        let current = if skins.contains_key("midnight") {
            "midnight".to_string()
        } else {
            skins.keys().next().cloned().unwrap_or_default()
        };
        Self { skins, current }
    }

    /// Carga skins personalizados desde `dir` (archivos `*.json`).
    ///
    /// Los skins inválidos se ignoran (registrando un aviso) para no romper
    /// la aplicación por un archivo corrupto del usuario.
    pub fn load_skins_from_dir(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match std::fs::read_to_string(&path)
                .map_err(|e| PlayerError::Config(e.to_string()))
                .and_then(|json| Skin::from_json(&json))
            {
                Ok(skin) => {
                    self.skins.insert(skin.name.to_lowercase(), skin);
                }
                Err(err) => eprintln!("ignorando {} : {err}", path.display()),
            }
        }
    }

    /// Nombres visibles de los skins disponibles, ordenados.
    pub fn names(&self) -> Vec<String> {
        self.skins.values().map(|s| s.name.clone()).collect()
    }

    /// Nombre del skin activo.
    pub fn current_name(&self) -> &str {
        &self.current
    }

    /// Cambia el skin activo por el indicado (por nombre visible o normalizado).
    ///
    /// Devuelve `false` si no existe.
    pub fn set_current(&mut self, name: &str) -> bool {
        let key = name.to_lowercase();
        if self.skins.contains_key(&key) {
            self.current = key;
            true
        } else {
            false
        }
    }

    /// Paleta del skin activo.
    ///
    /// Si el skin activo no existiera (no debería ocurrir), se usa el primer
    /// skin disponible o una paleta de reserva.
    pub fn palette(&self) -> Palette {
        let fallback = Palette {
            background: Color32::from_rgb(16, 16, 16),
            panel: Color32::from_rgb(24, 24, 24),
            surface: Color32::from_rgb(34, 34, 34),
            accent: Color32::from_rgb(51, 255, 102),
            accent_secondary: Color32::from_rgb(0, 200, 255),
            text: Color32::from_rgb(220, 220, 220),
            text_dim: Color32::from_rgb(130, 130, 130),
            progress_bg: Color32::from_rgb(45, 45, 45),
            warning: Color32::from_rgb(255, 85, 68),
            corner_radius: 8.0,
        };
        let Some(skin) = self
            .skins
            .get(&self.current)
            .or_else(|| self.skins.values().next())
        else {
            return fallback;
        };
        skin.to_palette().unwrap_or(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_json() -> String {
        serde_json::json!({
            "name": "Test Skin",
            "background": "#101010",
            "panel": "#181818",
            "surface": "#222222",
            "accent": "#33ff66",
            "accent_secondary": "#00c8ff",
            "text": "#dcdcdc",
            "text_dim": "#828282",
            "progress_bg": "#2d2d2d",
            "warning": "#ff5544"
        })
        .to_string()
    }

    #[test]
    fn skin_valido_se_convierte_a_paleta() {
        let skin = Skin::from_json(&valid_json()).expect("skin válido");
        let palette = skin.to_palette().expect("paleta válida");
        assert_eq!(palette.accent, Color32::from_rgb(0x33, 0xff, 0x66));
        assert_eq!(palette.background, Color32::from_rgb(0x10, 0x10, 0x10));
        // corner_radius tiene valor por defecto.
        assert_eq!(palette.corner_radius, 8.0);
    }

    #[test]
    fn skin_con_color_invalido_falla() {
        let mut json: serde_json::Value = serde_json::from_str(&valid_json()).unwrap();
        json["accent"] = serde_json::json!("no-es-color");
        let err = Skin::from_json(&json.to_string()).unwrap_err();
        assert!(err.to_string().contains("accent"));
    }

    #[test]
    fn skin_sin_nombre_falla() {
        let mut json: serde_json::Value = serde_json::from_str(&valid_json()).unwrap();
        json["name"] = serde_json::json!("   ");
        assert!(Skin::from_json(&json.to_string()).is_err());
    }

    #[test]
    fn skin_json_invalido_falla() {
        assert!(Skin::from_json("{ esto no es json").is_err());
    }

    #[test]
    fn skin_con_corner_radius_personalizado() {
        let mut json: serde_json::Value = serde_json::from_str(&valid_json()).unwrap();
        json["corner_radius"] = serde_json::json!(2.0);
        let skin = Skin::from_json(&json.to_string()).unwrap();
        assert_eq!(skin.to_palette().unwrap().corner_radius, 2.0);
    }

    #[test]
    fn corner_radius_negativo_falla() {
        let mut json: serde_json::Value = serde_json::from_str(&valid_json()).unwrap();
        json["corner_radius"] = serde_json::json!(-3.0);
        assert!(Skin::from_json(&json.to_string()).is_err());
    }

    #[test]
    fn gestor_incluye_skins_de_fabrica() {
        let manager = SkinManager::new();
        let names = manager.names();
        assert!(names.len() >= 4, "deben incluirse al menos 4 skins");
        assert!(names.iter().any(|n| n.to_lowercase().contains("midnight")));
    }

    #[test]
    fn gestor_cambia_skin_activo() {
        let mut manager = SkinManager::new();
        assert!(manager.set_current("neon"));
        assert_eq!(manager.current_name(), "neon");
        // case-insensitive
        assert!(manager.set_current("NEON"));
        // inexistente
        assert!(!manager.set_current("skin-que-no-existe"));
    }

    #[test]
    fn gestor_palette_nunca_falla() {
        let manager = SkinManager::new();
        let _ = manager.palette();
    }

    #[test]
    fn gestor_carga_skins_desde_directorio() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("custom.json"), valid_json()).unwrap();
        std::fs::write(dir.path().join("roto.json"), "{{{{").unwrap();
        std::fs::write(dir.path().join("texto.txt"), "hola").unwrap();

        let mut manager = SkinManager::new();
        let before = manager.names().len();
        manager.load_skins_from_dir(dir.path());
        // Se carga el válido; el corrupto y el .txt se ignoran sin panear.
        assert_eq!(manager.names().len(), before + 1);
        assert!(manager.set_current("test skin"));
        assert_eq!(manager.current_name(), "test skin");
    }

    #[test]
    fn directorio_inexistente_no_falla() {
        let mut manager = SkinManager::new();
        manager.load_skins_from_dir(Path::new("/ruta/que/no/existe"));
    }

    #[test]
    fn validacion_hex() {
        assert!(is_valid_hex("#aabbcc"));
        assert!(!is_valid_hex("aabbcc"));
        assert!(!is_valid_hex("#aabbccdd"));
        assert!(!is_valid_hex("#aabbzz"));
    }
}

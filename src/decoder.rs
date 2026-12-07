//! Decodificación de audio propia basada en `symphonia` 0.6.
//!
//! `rodio` 0.20 incluye un decodificador con `symphonia` 0.5.5 que falla con
//! el error `mpa: invalid main_data offset` en algunos archivos MP3 reales.
//! Para reproducirlos, este módulo implementa un [`rodio::source::Source`]
//! que decodifica directamente con `symphonia` 0.6 y entrega muestras `f32`
//! intercaladas, dejando a `rodio` la única responsabilidad de la salida de
//! audio por hardware.
//!
//! # Ejemplo
//!
//! ```no_run
//! use winamp_player::decoder::SymphoniaDecoder;
//! use rodio::source::Source;
//!
//! let mut decoder = SymphoniaDecoder::open(std::path::Path::new("cancion.mp3")).unwrap();
//! println!("duración: {:?}", decoder.total_duration());
//! let _muestra = decoder.next();
//! ```

use std::collections::VecDeque;
use std::fs::File;
use std::io;
use std::path::Path;
use std::time::Duration;

use rodio::source::{SeekError, Source};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::CodecParameters;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;
use symphonia::default;

/// Número de muestras `f32` reservadas en el buffer reutilizable de descodificación.
const SCRATCH_CAPACITY: usize = 1152 * 2;

/// Decodificador de audio de `symphonia` adaptado al `Source` de `rodio`.
///
/// Produce muestras `f32` intercaladas (interleaved). Es `Send`, por lo que
/// puede alimentarse directamente al `Sink` de `rodio`.
pub struct SymphoniaDecoder {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    /// Muestras `f32` intercaladas ya descodificadas y pendientes de entrega.
    queue: VecDeque<f32>,
    /// Buffer reutilizado para no reasignar en cada paquete.
    scratch: Vec<f32>,
    sample_rate: u32,
    channels: u16,
    duration: Option<Duration>,
    /// `true` cuando el contenedor llegó a su fin o produjo un error irrecuperable.
    done: bool,
}

impl SymphoniaDecoder {
    /// Abre y decodifica el archivo de audio en `path`.
    ///
    /// # Errors
    ///
    /// Devuelve un error si:
    /// - el archivo no puede abrirse ([`PlayerError::FileOpen`]),
    /// - ningún formato conocido reconoce el archivo o no tiene pista de audio
    ///   ([`PlayerError::Audio`]),
    /// - no existe decodificador para el códec de la pista ([`PlayerError::Audio`]).
    ///
    /// [`PlayerError::FileOpen`]: crate::PlayerError::FileOpen
    /// [`PlayerError::Audio`]: crate::PlayerError::Audio
    pub fn open(path: &Path) -> Result<Self, crate::PlayerError> {
        use crate::PlayerError;

        let file = File::open(path).map_err(|source| PlayerError::FileOpen {
            path: path.to_path_buf(),
            source,
        })?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());

        // La extensión ayuda al probe a elegir el demuxer correcto.
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let reader = default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| PlayerError::Audio(format!("{}: {e}", path.display())))?;

        let track = reader
            .tracks()
            .iter()
            .find(|t| {
                t.codec_params
                    .as_ref()
                    .is_some_and(CodecParameters::is_audio)
            })
            .ok_or_else(|| PlayerError::Audio(format!("sin pista de audio: {}", path.display())))?;
        let track_id = track.id;
        let params = track
            .codec_params
            .as_ref()
            .and_then(CodecParameters::audio)
            .ok_or_else(|| {
                PlayerError::Audio(format!("sin parámetros de audio: {}", path.display()))
            })?
            .clone();

        let decoder = default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(|e| {
                PlayerError::Audio(format!("códec no soportado en {}: {e}", path.display()))
            })?;

        let sample_rate = params.sample_rate.unwrap_or(44_100);
        let channels =
            u16::try_from(params.channels.as_ref().map_or(2, |c| c.count())).unwrap_or(2);

        // Duración estimada a partir de la pista del contenedor, si la conoce.
        let duration = match (track.duration, track.time_base) {
            (Some(dur), Some(tb)) => tb
                .calc_duration(dur)
                .map(|t| Duration::from_secs_f64(t.as_secs_f64())),
            _ => None,
        };

        Ok(Self {
            reader,
            decoder,
            track_id,
            queue: VecDeque::new(),
            scratch: vec![0.0; SCRATCH_CAPACITY],
            sample_rate,
            channels,
            duration,
            done: false,
        })
    }
}

impl Iterator for SymphoniaDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if let Some(sample) = self.queue.pop_front() {
                return Some(sample);
            }
            if self.done {
                return None;
            }
            match self.reader.next_packet() {
                Ok(Some(packet)) => {
                    if packet.track_id != self.track_id {
                        continue;
                    }
                    // Los errores de decodificación de un paquete concreto son
                    // recuperables: se omite el paquete y se sigue adelante.
                    match self.decoder.decode(&packet) {
                        Ok(buffer) => {
                            self.scratch.clear();
                            self.scratch.reserve(SCRATCH_CAPACITY);
                            buffer.copy_to_vec_interleaved(&mut self.scratch);
                            self.queue.extend(self.scratch.drain(..));
                        }
                        Err(SymphoniaError::ResetRequired) => {
                            // El códec pide reinicializarse (p. ej. tras un seek
                            // hecho por el propio contenedor).
                            self.decoder.reset();
                        }
                        Err(_) => {}
                    }
                }
                Ok(None) => self.done = true,
                Err(_) => self.done = true,
            }
        }
    }
}

impl Source for SymphoniaDecoder {
    fn current_frame_len(&self) -> Option<usize> {
        // La longitud de fotograma la decide el códec en cada paquete.
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }

    fn try_seek(&mut self, pos: Duration) -> std::result::Result<(), SeekError> {
        let invalid = || SeekError::Other(Box::new(io::Error::other("posición inválida")));
        let time = Time::try_new(
            i64::try_from(pos.as_secs()).map_err(|_| invalid())?,
            pos.subsec_nanos(),
        )
        .ok_or_else(invalid)?;
        self.reader
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|_| invalid())?;
        // Tras un seek el códec debe reinicializarse y se descartan las
        // muestras descodificadas pero aún no reproducidas.
        self.decoder.reset();
        self.queue.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Genera un WAV PCM mono de `secs` segundos con una rampa de amplitud.
    fn wav_mono(secs: u32) -> Vec<u8> {
        let rate = 44_100u32;
        let samples: Vec<i16> = (0..rate * secs)
            .map(|i| (i as i32 % 500 - 250) as i16)
            .collect();
        let data_size = (samples.len() * 2) as u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_size).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes()); // tamaño del fmt
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
        wav.extend_from_slice(&2u16.to_le_bytes()); // block align
        wav.extend_from_slice(&16u16.to_le_bytes()); // bits por muestra
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_size.to_le_bytes());
        for s in &samples {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        wav
    }

    #[test]
    fn descodifica_wav_mono_completo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tono.wav");
        std::fs::write(&path, wav_mono(1)).unwrap();

        let mut decoder = SymphoniaDecoder::open(&path).unwrap();
        assert_eq!(decoder.channels(), 1, "el WAV de prueba es mono");
        assert_eq!(decoder.sample_rate(), 44_100);

        let muestras: Vec<f32> = decoder.by_ref().take(44_100).collect();
        assert_eq!(
            muestras.len(),
            44_100,
            "debe entregar una muestra por fotograma"
        );
        assert!(
            muestras.iter().any(|&m| m > 0.0),
            "la rampa debe tener muestras positivas"
        );
        assert!(
            muestras.iter().any(|&m| m < 0.0),
            "la rampa debe tener muestras negativas"
        );
    }

    #[test]
    fn fin_de_archivo_termina_el_iterador() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tono.wav");
        std::fs::write(&path, wav_mono(1)).unwrap();

        let decoder = SymphoniaDecoder::open(&path).unwrap();
        let total = decoder.count();
        assert_eq!(
            total, 44_100,
            "el iterador debe agotarse exactamente al final del WAV"
        );
    }

    #[test]
    fn seek_en_wav_descarta_muestras_pendientes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tono.wav");
        std::fs::write(&path, wav_mono(2)).unwrap();

        let mut decoder = SymphoniaDecoder::open(&path).unwrap();
        // Consume medio segundo y salta al segundo 1.
        let _: Vec<f32> = decoder.by_ref().take(22_050).collect();
        decoder.try_seek(Duration::from_secs(1)).unwrap();
        assert!(
            decoder.queue.is_empty(),
            "el seek debe vaciar la cola interna"
        );

        let despues: Vec<f32> = decoder.by_ref().take(100).collect();
        assert_eq!(
            despues.len(),
            100,
            "tras el seek debe seguir entregando muestras"
        );
    }

    #[test]
    fn archivo_invalido_devuelve_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("basura.mp3");
        std::fs::write(&path, b"esto no es audio").unwrap();

        let resultado = SymphoniaDecoder::open(&path);
        assert!(
            resultado.is_err(),
            "un archivo que no es audio debe fallar al abrirse"
        );
    }

    #[test]
    fn archivo_inexistente_devuelve_error_de_apertura() {
        let resultado = SymphoniaDecoder::open(Path::new("/no/existe/archivo.mp3"));
        assert!(matches!(
            resultado,
            Err(crate::PlayerError::FileOpen { .. })
        ));
    }
}

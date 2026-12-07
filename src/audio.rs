//! Motor de reproducción sobre `rodio`.
//!
//! La decodificación no la hace rodio (cuyo `symphonia` 0.5.5 falla en algunos
//! MP3 reales), sino [`crate::decoder::SymphoniaDecoder`], una fuente propia
//! sobre `symphonia` 0.6. `rodio` se usa solo para la salida de audio.
//!
//! Incluye:
//! - [`PositionClock`]: reloj de posición propio, independiente del hardware,
//!   que soporta pausa y búsqueda (seek) y es unitamente testeable.
//! - [`AmplitudeCapture`]: fuente envoltorio que mide la amplitud de las
//!   muestras decodificadas para alimentar el visualizador.
//! - [`AudioEngine`]: fachada de alto nivel (reproducir, pausar, volumen…).

use std::sync::mpsc;
use std::time::{Duration, Instant};

use rodio::source::{SeekError, Source};
use rodio::{OutputStream, OutputStreamHandle, Sample, Sink};

use crate::decoder::SymphoniaDecoder;
use crate::playlist::Track;
use crate::{PlayerError, Result};

/// Muestras consumidas antes de publicar un pico de amplitud.
const PEAK_REPORT_INTERVAL: u32 = 1024;

/// Estado de reproducción del motor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    /// Detenido, sin pista cargada.
    #[default]
    Stopped,
    /// Reproduciendo.
    Playing,
    /// En pausa.
    Paused,
}

/// Reloj de posición de reproducción.
///
/// Acumula el tiempo reproducido (`offset`) y mide el tiempo transcurrido
/// desde el último inicio (`since`), lo que permite pausar y buscar sin
/// depender del estado interno de rodio.
#[derive(Debug, Clone, Default)]
pub struct PositionClock {
    offset: Duration,
    since: Option<Instant>,
}

impl PositionClock {
    /// Reloj nuevo, en cero y detenido.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inicia (o reanuda) el conteo.
    pub fn start(&mut self) {
        self.since = Some(Instant::now());
    }

    /// Pausa el conteo acumulando el tiempo transcurrido.
    pub fn pause(&mut self) {
        if let Some(since) = self.since.take() {
            self.offset += since.elapsed();
        }
    }

    /// Detiene el reloj y lo deja a cero.
    pub fn reset(&mut self) {
        self.offset = Duration::ZERO;
        self.since = None;
    }

    /// Salta a la posición `target` (seek). La medición continúa desde el
    /// nuevo punto.
    pub fn seek(&mut self, target: Duration) {
        self.offset = target;
        self.since = Some(Instant::now());
    }

    /// Posición actual.
    pub fn position(&self) -> Duration {
        match self.since {
            Some(since) => self.offset + since.elapsed(),
            None => self.offset,
        }
    }

    /// `true` si el reloj está en marcha.
    pub fn running(&self) -> bool {
        self.since.is_some()
    }
}

/// Fuente envoltorio que mide la amplitud (pico) de las muestras decodificadas
/// y las publica periódicamente por un canal, reenviándolas sin alterar.
///
/// Debe colocarse *envolviendo* la fuente del decodificador, no antes en la
/// cola del `Sink`.
pub struct AmplitudeCapture<S> {
    inner: S,
    peak: f32,
    seen: u32,
    tx: mpsc::Sender<f32>,
}

/// Envuelve una fuente con captura de amplitud.
///
/// Devuelve la fuente envuelta y el receptor de picos en el rango `0.0..=1.0`.
pub fn capture_amplitude<S>(source: S) -> (AmplitudeCapture<S>, mpsc::Receiver<f32>)
where
    S: Source + Send + 'static,
    S::Item: Sample,
{
    let (tx, rx) = mpsc::channel();
    (
        AmplitudeCapture {
            inner: source,
            peak: 0.0,
            seen: 0,
            tx,
        },
        rx,
    )
}

impl<S> Iterator for AmplitudeCapture<S>
where
    S: Iterator,
    S::Item: Sample,
{
    type Item = S::Item;

    fn next(&mut self) -> Option<S::Item> {
        let item = self.inner.next()?;
        let amplitude = item.to_f32().abs();
        self.peak = self.peak.max(amplitude);
        self.seen = self.seen.wrapping_add(1);
        if self.seen.is_multiple_of(PEAK_REPORT_INTERVAL) {
            let peak = std::mem::take(&mut self.peak);
            // El receptor puede haber desaparecido; perder picos es
            // irrelevante para un visualizador.
            let _ = self.tx.send(peak);
        }
        Some(item)
    }
}

impl<S> Source for AmplitudeCapture<S>
where
    S: Source + Iterator,
    S::Item: Sample,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> std::result::Result<(), SeekError> {
        self.inner.try_seek(pos)
    }
}

/// Fachada del motor de audio.
///
/// Mantiene el `OutputStream` vivo, el `Sink` de rodio, el reloj de posición
/// y el estado de reproducción.
pub struct AudioEngine {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Option<Sink>,
    amp_rx: Option<mpsc::Receiver<f32>>,
    clock: PositionClock,
    state: PlaybackState,
    volume: f32,
    duration: Duration,
}

impl AudioEngine {
    /// Crea el motor con la salida de audio por defecto del sistema.
    ///
    /// # Errors
    ///
    /// Devuelve error si no hay dispositivo de audio disponible.
    pub fn new() -> Result<Self> {
        let (stream, handle) =
            rodio::OutputStream::try_default().map_err(|e| PlayerError::Audio(e.to_string()))?;
        Ok(Self::with_parts(stream, handle))
    }

    /// Crea el motor a partir de una salida de audio ya abierta
    /// (útil en pruebas).
    pub fn with_parts(stream: OutputStream, handle: OutputStreamHandle) -> Self {
        Self {
            _stream: stream,
            handle,
            sink: None,
            amp_rx: None,
            clock: PositionClock::new(),
            state: PlaybackState::Stopped,
            volume: 0.7,
            duration: Duration::ZERO,
        }
    }

    /// Estado actual de reproducción.
    pub fn state(&self) -> PlaybackState {
        self.state
    }

    /// Volumen actual (0.0 a 1.0).
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Duración de la pista cargada.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// Posición actual de reproducción.
    pub fn position(&self) -> Duration {
        self.clock.position().min(self.duration)
    }

    /// Receptor de picos de amplitud para el visualizador.
    ///
    /// Devuelve el receptor de la pista en reproducción, o uno nuevo vacío si
    /// no hay pista activa.
    pub fn amplitude_receiver(&mut self) -> mpsc::Receiver<f32> {
        self.amp_rx.take().unwrap_or_else(|| mpsc::channel().1)
    }

    /// Establece el volumen (se recorta al rango 0.0..=1.0).
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(sink) = &self.sink {
            sink.set_volume(self.volume);
        }
    }

    /// Carga y reproduce una pista. Reemplaza la que hubiera sonando.
    ///
    /// # Errors
    ///
    /// Devuelve error si el archivo no se puede abrir o decodificar.
    pub fn play(&mut self, track: &Track) -> Result<()> {
        self.stop_internal();

        let decoder = SymphoniaDecoder::open(&track.path)?;

        let (capture, rx) = capture_amplitude(decoder);
        self.amp_rx = Some(rx);

        let sink = Sink::try_new(&self.handle).map_err(|e| PlayerError::Audio(e.to_string()))?;
        sink.append(capture);
        sink.set_volume(self.volume);

        self.duration = track.duration;
        self.clock.reset();
        self.clock.start();
        self.state = PlaybackState::Playing;
        self.sink = Some(sink);
        Ok(())
    }

    /// Pausa la reproducción.
    pub fn pause(&mut self) {
        if self.state == PlaybackState::Playing {
            if let Some(sink) = &self.sink {
                sink.pause();
            }
            self.clock.pause();
            self.state = PlaybackState::Paused;
        }
    }

    /// Reanuda la reproducción pausada.
    pub fn resume(&mut self) {
        if self.state == PlaybackState::Paused {
            if let Some(sink) = &self.sink {
                sink.play();
            }
            self.clock.start();
            self.state = PlaybackState::Playing;
        }
    }

    /// Alterna entre reproducir y pausar.
    ///
    /// Devuelve el estado resultante.
    pub fn toggle(&mut self) -> PlaybackState {
        match self.state {
            PlaybackState::Playing => self.pause(),
            PlaybackState::Paused => self.resume(),
            PlaybackState::Stopped => {}
        }
        self.state
    }

    /// Detiene la reproducción y libera la pista.
    pub fn stop(&mut self) {
        self.stop_internal();
        self.state = PlaybackState::Stopped;
        self.duration = Duration::ZERO;
        self.clock.reset();
    }

    /// Busca a la posición `target`.
    ///
    /// Devuelve error si el códec no soporta la búsqueda.
    pub fn seek(&mut self, target: Duration) -> Result<()> {
        if self.state == PlaybackState::Stopped {
            return Ok(());
        }
        let target = target.min(self.duration);
        if let Some(sink) = &self.sink {
            sink.try_seek(target)
                .map_err(|e| PlayerError::Audio(format!("seek no soportado: {e}")))?;
        }
        self.clock.seek(target);
        Ok(())
    }

    /// `true` si la pista cargada terminó de sonar.
    pub fn is_finished(&self) -> bool {
        self.state == PlaybackState::Playing && self.sink.as_ref().is_some_and(Sink::empty)
    }

    fn stop_internal(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop_internal();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Crea un par (salida, manejador) o `None` si no hay audio en el equipo.
    /// Las pruebas que dependen de hardware se omiten en ese caso.
    fn try_audio_parts() -> Option<(OutputStream, OutputStreamHandle)> {
        rodio::OutputStream::try_default().ok()
    }

    /// WAV PCM mono 16-bit de `seconds` segundos con una onda seno.
    fn wav_bytes(seconds: u32) -> Vec<u8> {
        let data_len = 44_100 * 2 * seconds;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&44_100u32.to_le_bytes());
        bytes.extend_from_slice(&88_200u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..data_len / 2 {
            let s = ((i as f32 * 0.02).sin() * 10_000.0) as i16;
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn clock_empieza_en_cero() {
        let clock = PositionClock::new();
        assert_eq!(clock.position(), Duration::ZERO);
        assert!(!clock.running());
    }

    #[test]
    fn clock_corre_desde_start() {
        let mut clock = PositionClock::new();
        clock.start();
        std::thread::sleep(Duration::from_millis(60));
        assert!(clock.position() >= Duration::from_millis(40));
        assert!(clock.running());
    }

    #[test]
    fn clock_pausa_congela_la_posicion() {
        let mut clock = PositionClock::new();
        clock.start();
        std::thread::sleep(Duration::from_millis(60));
        clock.pause();
        let frozen = clock.position();
        assert!(!clock.running());
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(clock.position(), frozen);
    }

    #[test]
    fn clock_reanudar_acumula_tiempo() {
        let mut clock = PositionClock::new();
        clock.start();
        std::thread::sleep(Duration::from_millis(50));
        clock.pause();
        std::thread::sleep(Duration::from_millis(50));
        clock.start();
        std::thread::sleep(Duration::from_millis(50));
        // Debe rondar los 100 ms efectivos, no los 150 ms de reloj de pared.
        let pos = clock.position();
        assert!(pos >= Duration::from_millis(90), "posición: {pos:?}");
        assert!(pos < Duration::from_millis(145), "posición: {pos:?}");
    }

    #[test]
    fn clock_seek_salta_de_posicion() {
        let mut clock = PositionClock::new();
        clock.seek(Duration::from_secs(30));
        assert!(
            (clock.position() - Duration::from_secs(30)) < Duration::from_millis(50),
            "posición: {:?}",
            clock.position()
        );
    }

    #[test]
    fn clock_reset_vuelve_a_cero() {
        let mut clock = PositionClock::new();
        clock.start();
        clock.pause();
        clock.reset();
        assert_eq!(clock.position(), Duration::ZERO);
        assert!(!clock.running());
    }

    #[test]
    fn amplitude_capture_reenvia_muestras_y_mide_picos() {
        // Fuente trivial: cuenta ascendente en i16.
        let counter = TestSource { remaining: 10_000 };
        let (capture, rx) = capture_amplitude(counter);
        assert_eq!(capture.channels(), 1);

        let received: Vec<i16> = capture.collect();
        assert_eq!(received.len(), 10_000);
        assert_eq!(received[0], 9_999);
        assert_eq!(received[9_999], 0);

        // Al procesar > 1024 muestras debe haber publicado al menos un pico.
        let mut peaks = 0;
        while rx.try_recv().is_ok() {
            peaks += 1;
        }
        assert!(peaks >= 1);
    }

    /// Fuente de prueba: emite `0, 1, 2, ...` en `i16`.
    struct TestSource {
        remaining: usize,
    }

    impl Iterator for TestSource {
        type Item = i16;

        fn next(&mut self) -> Option<i16> {
            if self.remaining == 0 {
                return None;
            }
            self.remaining -= 1;
            Some(self.remaining as i16)
        }
    }

    impl rodio::Source for TestSource {
        fn current_frame_len(&self) -> Option<usize> {
            Some(self.remaining)
        }

        fn channels(&self) -> u16 {
            1
        }

        fn sample_rate(&self) -> u32 {
            44_100
        }

        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }

    #[test]
    fn volumen_se_recorta_al_rango() {
        let Some((stream, handle)) = try_audio_parts() else {
            eprintln!("sin audio: prueba omitida");
            return;
        };
        let mut engine = AudioEngine::with_parts(stream, handle);
        engine.set_volume(2.5);
        assert_eq!(engine.volume(), 1.0);
        engine.set_volume(-1.0);
        assert_eq!(engine.volume(), 0.0);
        engine.set_volume(0.4);
        assert_eq!(engine.volume(), 0.4);
    }

    #[test]
    fn motor_nuevo_empieza_detenido() {
        let Some((stream, handle)) = try_audio_parts() else {
            eprintln!("sin audio: prueba omitida");
            return;
        };
        let engine = AudioEngine::with_parts(stream, handle);
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert_eq!(engine.position(), Duration::ZERO);
        assert!(!engine.is_finished());
    }

    #[test]
    fn reproducir_archivo_invalido_devuelve_error() {
        let Some((stream, handle)) = try_audio_parts() else {
            eprintln!("sin audio: prueba omitida");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("roto.mp3");
        std::fs::write(&path, b"basura").unwrap();
        let track = Track::from_path(path);

        let mut engine = AudioEngine::with_parts(stream, handle);
        assert!(engine.play(&track).is_err());
        assert_eq!(engine.state(), PlaybackState::Stopped);
    }

    #[test]
    fn reproducir_pausar_y_seek_wav_real() {
        let Some((stream, handle)) = try_audio_parts() else {
            eprintln!("sin audio: prueba omitida");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tono.wav");
        std::fs::write(&path, wav_bytes(2)).unwrap();

        let track = crate::library::read_track(&path).unwrap();
        let mut engine = AudioEngine::with_parts(stream, handle);

        engine.play(&track).unwrap();
        assert_eq!(engine.state(), PlaybackState::Playing);
        assert!(engine.duration() > Duration::from_secs(1));

        engine.pause();
        assert_eq!(engine.state(), PlaybackState::Paused);
        let pos = engine.position();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(engine.position(), pos, "la posición debe congelarse");

        engine.resume();
        assert_eq!(engine.state(), PlaybackState::Playing);

        engine.seek(Duration::from_millis(500)).ok(); // puede no soportarse
        assert!(engine.position() >= Duration::from_millis(500));

        engine.stop();
        assert_eq!(engine.state(), PlaybackState::Stopped);
    }
}

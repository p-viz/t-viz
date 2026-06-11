pub mod app;
pub mod frame;
pub mod state;

pub use app::VisualizerApp;
pub use state::{AppState, EngineState};

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ringbuf::HeapRb;

use crate::audio::{AudioEngine, AudioFormat};

/// Main engine orchestration.
///
/// Wraps the AudioEngine and provides a unified interface for the main loop.
/// Exposes ring buffer access for FFT processor in the main loop.
pub struct Engine {
    pub audio: AudioEngine,
}

impl Engine {
    /// Create a new Engine with a fresh AudioEngine.
    pub fn new() -> Self {
        Self {
            audio: AudioEngine::new(),
        }
    }

    /// Load an audio file from the given path.
    pub fn load(&mut self, path: &str) -> Result<AudioFormat, crate::audio::AudioError> {
        self.audio.load(path)
    }

    /// Start playback.
    pub fn play(&mut self) -> Result<(), crate::audio::PlayerError> {
        self.audio.play()?;
        Ok(())
    }

    /// Pause playback.
    pub fn pause(&mut self) {
        self.audio.pause();
    }

    /// Stop playback.
    pub fn stop(&mut self) {
        self.audio.stop();
    }

    /// Start loopback capture from the default output device.
    pub fn start_loopback(&mut self) -> Result<(), crate::audio::PlayerError> {
        self.audio.start_loopback()
    }

    /// Move playback position to the specified absolute time within the loaded audio.
    ///
    /// On success returns the actual position (as `Duration`) that playback was moved to.
    /// On failure returns a `crate::audio::SeekError` which contains the actual seeked position when applicable.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    /// use t_viz::engine::Engine;
    /// let mut engine = Engine::new();
    /// // Attempt to seek to 10 seconds; callers should handle the Result according to their needs.
    /// let _ = engine.seek(Duration::from_secs(10));
    /// ```
    pub fn seek(&mut self, position: Duration) -> Result<Duration, crate::audio::SeekError> {
        self.audio.seek(position)
    }

    /// Expose ring buffer reference for cpal playback callback access.
    pub fn player_ring_buffer(&self) -> Arc<Mutex<HeapRb<f32>>> {
        self.audio.player_ring_buffer()
    }

    /// Check if the current track has ended (EOF detected by decode thread).
    pub fn track_ended(&self) -> bool {
        self.audio.track_ended()
    }

    /// Get the sample rate of the currently loaded audio.
    pub fn sample_rate(&self) -> u32 {
        self.audio.sample_rate()
    }

    /// Get the number of channels of the currently loaded audio.
    pub fn channels(&self) -> u16 {
        self.audio.channels()
    }


    /// Expose dedicated FFT snapshot buffer.
    ///
    /// Updated by the decode thread each cycle. The main loop reads from this
    /// instead of the ring buffer, eliminating consumer competition with cpal.
    pub fn player_fft_buffer(&self) -> Arc<Mutex<Vec<f32>>> {
        self.audio.player_fft_buffer()
    }

    /// Get the track metadata of the currently loaded audio.
    pub fn get_track_meta(&self) -> Option<crate::audio::TrackMeta> {
        self.audio.get_track_meta()
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

pub mod loader;
pub mod player;
pub mod scan;
pub mod seek;

pub use loader::{AudioError, AudioLoader, AudioFormat, LoadedAudio, TrackMeta};
pub use player::{AudioPlayer, PlayerError};
pub use scan::*;
pub use seek::{SeekTarget, SeekError};

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ringbuf::HeapRb;

/// Unified audio engine that orchestrates loading, playback, and seeking.
pub struct AudioEngine {
    loader: AudioLoader,
    player: Option<AudioPlayer>,
    dummy_buffer: Arc<Mutex<HeapRb<f32>>>,
    dummy_fft_buffer: Arc<Mutex<Vec<f32>>>,
}

impl AudioEngine {
    /// Create a new empty AudioEngine.
    pub fn new() -> Self {
        Self {
            loader: AudioLoader::new(),
            player: None,
            dummy_buffer: Arc::new(Mutex::new(HeapRb::<f32>::new(4096))),
            dummy_fft_buffer: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Load an audio file from the given path.
    ///
    /// Calls loader.load(path), stores LoadedAudio, and creates AudioPlayer from it.
    /// Returns the AudioFormat of the loaded file.
    pub fn load(&mut self, path: &str) -> Result<AudioFormat, AudioError> {
        // Clear current player first so we don't leave a stale player on failure
        self.player = None;

        let (loaded, meta) = self.loader.load(path)?;
        let format = loaded.format.clone();

        // Create player from loaded audio (moves loaded into player)
        let player = AudioPlayer::new(loaded, Some(meta))
            .map_err(|e| AudioError::Decode(e.to_string()))?;

        self.player = Some(player);

        Ok(format)
    }

    /// Start playback.
    pub fn play(&mut self) -> Result<(), PlayerError> {
        self.player
            .as_mut()
            .ok_or_else(|| PlayerError::Config("no audio loaded".to_string()))?
            .play()
    }

    /// Pause playback.
    pub fn pause(&mut self) {
        if let Some(ref mut player) = self.player {
            player.pause();
        }
    }

    /// Stop playback.
    pub fn stop(&mut self) {
        if let Some(ref mut player) = self.player {
            player.stop();
        }
    }

    /// Seek to the given time position.
    pub fn seek(&mut self, position: Duration) -> Result<(), SeekError> {
        let player = self.player.as_mut().ok_or_else(|| {
            SeekError::DecodeError("no player created".to_string())
        })?;

        let target = SeekTarget { position };
        player.seek(target)?;

        Ok(())
    }

    /// Return true if currently playing.
    pub fn is_playing(&self) -> bool {
        self.player.as_ref().map(|p| p.is_playing()).unwrap_or(false)
    }

    /// Expose ring buffer reference for cpal playback callback.
    /// Falls back to an empty dummy buffer when no audio is loaded (demo mode).
    pub fn player_ring_buffer(&self) -> Arc<Mutex<HeapRb<f32>>> {
        self.player
            .as_ref()
            .map(|p| p.ring_buffer())
            .unwrap_or_else(|| self.dummy_buffer.clone())
    }

    /// Get the sample rate of the currently loaded audio, or 44100 if no audio loaded.
    pub fn sample_rate(&self) -> u32 {
        self.player
            .as_ref()
            .map(|p| p.sample_rate())
            .unwrap_or(44100)
    }

    /// Check if the current track has ended (EOF detected by decode thread).
    pub fn track_ended(&self) -> bool {
        self.player
            .as_ref()
            .map(|p| p.has_track_ended())
            .unwrap_or(false)
    }

    /// Expose FFT snapshot buffer (dedicated — not shared with cpal).
    /// Falls back to an empty dummy buffer when no audio is loaded.
    pub fn player_fft_buffer(&self) -> Arc<Mutex<Vec<f32>>> {
        self.player
            .as_ref()
            .map(|p| p.fft_buffer())
            .unwrap_or_else(|| self.dummy_fft_buffer.clone())
    }

    /// Get the track metadata of the currently loaded audio.
    pub fn get_track_meta(&self) -> Option<crate::audio::TrackMeta> {
        self.player.as_ref().and_then(|p| p.get_track_meta())
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

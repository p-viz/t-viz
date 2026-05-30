/// Application configuration with sensible defaults.
pub struct Settings {
    pub sample_rate: u32,
    pub beat_threshold: f32,
    pub ring_buffer_frames: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sample_rate: 44100,
            beat_threshold: 1.5,
            ring_buffer_frames: 16384,
        }
    }
}

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::probe::Hint;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::meta::{MetadataOptions, StandardTagKey};

/// Error types for audio loading operations.
#[derive(Debug)]
pub enum AudioError {
    /// File not found at the given path.
    NotFound,
    /// Error during decoding.
    Decode(String),
    /// Error parsing format metadata.
    Format(String),
    /// Audio format is not supported by symphonia.
    UnsupportedFormat(String),
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AudioError::NotFound => write!(f, "audio file not found"),
            AudioError::Decode(msg) => write!(f, "decode error: {}", msg),
            AudioError::Format(msg) => write!(f, "format error: {}", msg),
            AudioError::UnsupportedFormat(msg) => write!(f, "unsupported format: {}", msg),
        }
    }
}

impl std::error::Error for AudioError {}

/// Audio format metadata extracted from a loaded file.
#[derive(Debug, Clone)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub total_samples: u64,
}

/// Metadata extracted from ID3/Vorbis/RIFF tags during audio probe.
#[derive(Debug, Clone, Default)]
pub struct TrackMeta {
    pub title: String,
    pub album: String,
    pub artist: String,
}

/// Metadata returned after loading an audio file.
/// Contains the decoder and format reader for streaming playback.
pub struct LoadedAudio {
    pub format: AudioFormat,
    pub decoder: Box<dyn symphonia::core::codecs::Decoder>,
    pub format_reader: Box<dyn FormatReader>,
    pub total_samples: u64,
    pub track_id: u32,
}

/// Loads audio files using symphonia decoder.
pub struct AudioLoader;

impl AudioLoader {
    /// Create a new AudioLoader.
    pub fn new() -> Self {
        Self
    }

    /// Load an audio file from the given path.
    ///
    /// Opens the file, probes its format with symphonia, extracts
    /// AudioFormat (sample_rate, channels, total_samples), and returns
    /// a LoadedAudio struct containing the decoder and format reader
    /// for streaming playback.
  pub fn load(&self, path: &str) -> Result<(LoadedAudio, TrackMeta), AudioError> {
        // 1. Open file for symphonia decoding
        let file = File::open(path).map_err(|_| AudioError::NotFound)?;
        let mss = symphonia::core::io::MediaSourceStream::new(Box::new(file), Default::default());

        // 2. Probe format using file extension hint
        let mut hint = Hint::new();
        if let Some(ext) = Path::new(path).extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let fmt_opts: FormatOptions = Default::default();
        let meta_opts: MetadataOptions = Default::default();

        // probe().format() returns ProbeResult which contains:
        // - .format: the FormatReader (consumed below)
        // - .metadata: ProbedMetadata with probe-level tags, accessible via .get()
        let mut probe_result = symphonia::default::get_probe()
            .format(&hint, mss, &fmt_opts, &meta_opts)
            .map_err(|e| match e {
                SymphoniaError::Unsupported(_) => {
                    AudioError::UnsupportedFormat(e.to_string())
                }
                SymphoniaError::IoError(_) => AudioError::Format(e.to_string()),
                _ => AudioError::Format(e.to_string()),
            })?;

        // Extract metadata from probe-level metadata (populated during probing).
        // probe_result.metadata.get() accesses ProbedMetadata::get() which is public.
        // This covers metadata found BEFORE the container format marker (e.g., ID3v2 in MP3).
        let mut track_meta = TrackMeta::default();
        if let Some(metadata) = probe_result.metadata.get() {
            if let Some(revision) = metadata.current() {
                for tag in revision.tags() {
                    match tag.std_key {
                        Some(StandardTagKey::TrackTitle) => {
                            track_meta.title = format!("{}", tag.value);
                        }
                        Some(StandardTagKey::Artist) => {
                            track_meta.artist = format!("{}", tag.value);
                        }
                        Some(StandardTagKey::Album) => {
                            track_meta.album = format!("{}", tag.value);
                        }
                        _ => {}
                    }
                }
            }
        }

        // If probe-level metadata yielded nothing, try format-level metadata.
        // format_reader.metadata().current() accesses metadata parsed INSIDE the
        // container (e.g., Vorbis comments in FLAC/OGG, RIFF/INFO in WAV).
        if track_meta.title.is_empty() && track_meta.album.is_empty() && track_meta.artist.is_empty() {
            if let Some(revision) = probe_result.format.metadata().current() {
                for tag in revision.tags() {
                    match tag.std_key {
                        Some(StandardTagKey::TrackTitle) => {
                            track_meta.title = format!("{}", tag.value);
                        }
                        Some(StandardTagKey::Artist) => {
                            track_meta.artist = format!("{}", tag.value);
                        }
                        Some(StandardTagKey::Album) => {
                            track_meta.album = format!("{}", tag.value);
                        }
                        _ => {}
                    }
                }
            }
        }

        let format_reader = probe_result.format;

        // 3. Get default audio track
        let track = format_reader
            .default_track()
            .ok_or_else(|| AudioError::Format("no default audio track found".to_string()))?;

        let track_id = track.id;

        // 4. Extract AudioFormat from track codec params
        let codec_params = &track.codec_params;

        let sample_rate = codec_params
            .sample_rate
            .unwrap_or(44100);
        let channels = codec_params
            .channels
            .map(|c| c.count() as u16)
            .unwrap_or(2);

        // Calculate total samples from duration and time_base
        let total_samples = if let (Some(time_base), Some(duration_frames)) =
            (codec_params.time_base, codec_params.n_frames)
        {
            let time = time_base.calc_time(duration_frames);
            ((time.seconds as f64 + time.frac) * sample_rate as f64) as u64
        } else {
            // Fall back to n_frames if available
            codec_params.n_frames.unwrap_or(0)
        };

        let audio_format = AudioFormat {
            sample_rate,
            channels,
            total_samples,
        };

        // 5. Create decoder
        let dec_opts = DecoderOptions {
            verify: false,
        };

        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &dec_opts)
            .map_err(|e| AudioError::Decode(e.to_string()))?;

        Ok((LoadedAudio {
            format: audio_format,
            decoder,
            format_reader,
            total_samples,
            track_id,
        }, track_meta))
    }
}

impl Default for AudioLoader {
    fn default() -> Self {
        Self::new()
    }
}

/// Decode a single packet into interleaved f32 samples using SampleBuffer.
/// Returns None if the decoded data is not PCM f32.
pub fn decode_packet_to_f32(
    decoder: &mut dyn symphonia::core::codecs::Decoder,
    packet: &symphonia::core::formats::Packet,
) -> Result<Vec<f32>, AudioError> {
    let audio_buf = decoder
        .decode(packet)
        .map_err(|e| AudioError::Decode(e.to_string()))?;

    let n_frames = audio_buf.frames();
    if n_frames == 0 {
        return Ok(Vec::new());
    }

    let spec = audio_buf.spec();
    let n_channels = spec.channels.count();
    let _n_samples = n_frames * n_channels;

    // Create a SampleBuffer for f32 interleaved output
    let mut sample_buf = SampleBuffer::<f32>::new(n_frames as u64, *spec);
    sample_buf.copy_interleaved_ref(audio_buf);

    Ok(sample_buf.samples().to_vec())
}



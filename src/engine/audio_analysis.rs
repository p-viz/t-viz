use crate::fft::bands;
use crate::fft::eq_bins::{EqBinCenters, FFT_SIZE, LinearBinCenters, NUM_EQ_BINS};
use crate::fft::features::BeatDetector;
use crate::fft::processor::FFTProcessor;
use rustfft::num_complex::Complex;

pub(crate) struct AudioAnalysisState {
    pub(crate) fft_processor: FFTProcessor,
    pub(crate) spectrum_copy: Vec<Complex<f32>>,
    pub(crate) left_spectrum: Vec<Complex<f32>>,
    pub(crate) right_spectrum: Vec<Complex<f32>>,
    pub(crate) current_sample_rate: f32,
    pub(crate) band_config: crate::fft::bands::BandConfig,
    pub(crate) beat_detector: BeatDetector,
    pub(crate) eq_centers: EqBinCenters,
    pub(crate) linear_centers: LinearBinCenters,
    pub(crate) prev_eq_bins: [f32; NUM_EQ_BINS],
    pub(crate) eq_rolling_max: f32,
    pub(crate) prev_linear_bins_l: [f32; NUM_EQ_BINS],
    pub(crate) prev_linear_bins_r: [f32; NUM_EQ_BINS],
    pub(crate) linear_rolling_max_l: f32,
    pub(crate) linear_rolling_max_r: f32,
    pub(crate) prev_milkdrop_bins_l: [f32; NUM_EQ_BINS],
    pub(crate) prev_milkdrop_bins_r: [f32; NUM_EQ_BINS],
    pub(crate) milkdrop_rolling_max_l: f32,
    pub(crate) milkdrop_rolling_max_r: f32,
    pub(crate) milkdrop_bass_avg: f32,
    pub(crate) milkdrop_mid_avg: f32,
    pub(crate) milkdrop_treble_avg: f32,
    pub(crate) milkdrop_bass_long_avg: f32,
    pub(crate) milkdrop_mid_long_avg: f32,
    pub(crate) milkdrop_treble_long_avg: f32,
    pub(crate) milkdrop_frame_count: usize,
    pub(crate) is_milkdrop: bool,
    pub(crate) fft_attack: f32,
    pub(crate) fft_decay: f32,
    pub(crate) read_buf: Vec<f32>,
    pub(crate) last_beat: bool,
    pub(crate) left_history: Vec<f32>,
    pub(crate) right_history: Vec<f32>,
}

impl AudioAnalysisState {
    pub(crate) fn new(sample_rate: f32) -> Self {
        let fft_processor = FFTProcessor::new(FFT_SIZE);
        let spectrum_copy = vec![Complex::default(); FFT_SIZE / 2 + 1];
        let left_spectrum = vec![Complex::default(); FFT_SIZE / 2 + 1];
        let right_spectrum = vec![Complex::default(); FFT_SIZE / 2 + 1];
        let band_config = bands::default_band_config(FFT_SIZE, sample_rate);
        let beat_detector = BeatDetector::new(0.3, 120);
        let eq_centers = EqBinCenters::new();
        let linear_centers = LinearBinCenters::new(sample_rate, sample_rate / 4.0);

        Self {
            fft_processor,
            spectrum_copy,
            left_spectrum,
            right_spectrum,
            current_sample_rate: sample_rate,
            band_config,
            beat_detector,
            eq_centers,
            linear_centers,
            prev_eq_bins: [0.0; NUM_EQ_BINS],
            eq_rolling_max: 0.0,
            prev_linear_bins_l: [0.0; NUM_EQ_BINS],
            prev_linear_bins_r: [0.0; NUM_EQ_BINS],
            linear_rolling_max_l: 0.0,
            linear_rolling_max_r: 0.0,
            prev_milkdrop_bins_l: [0.0; NUM_EQ_BINS],
            prev_milkdrop_bins_r: [0.0; NUM_EQ_BINS],
            milkdrop_rolling_max_l: 0.0,
            milkdrop_rolling_max_r: 0.0,
            milkdrop_bass_avg: 1.0,
            milkdrop_mid_avg: 1.0,
            milkdrop_treble_avg: 1.0,
            milkdrop_bass_long_avg: 1.0,
            milkdrop_mid_long_avg: 1.0,
            milkdrop_treble_long_avg: 1.0,
            milkdrop_frame_count: 0,
            is_milkdrop: false,
            fft_attack: 0.15,
            fft_decay: 0.15,
            read_buf: vec![0.0f32; FFT_SIZE * 2],
            last_beat: false,
            left_history: vec![0.0f32; FFT_SIZE],
            right_history: vec![0.0f32; FFT_SIZE],
        }
    }
}

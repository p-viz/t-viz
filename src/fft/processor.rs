use realfft::RealFftPlanner;
use realfft::RealToComplex;
use rustfft::num_complex::Complex;
use std::sync::Arc;

/// Performs FFT analysis on audio samples using rustfft + realfft.
///
/// Uses pre-allocated buffers to avoid allocations in the hot path.
/// Applies a Hann window before FFT to reduce spectral leakage.
pub struct FFTProcessor {
    fft_size: usize,
    _planner: RealFftPlanner<f32>,
    fft: Option<Arc<dyn RealToComplex<f32>>>,
    window: Vec<f32>,
    input_buffer: Option<Vec<f32>>,
    spectrum_buffer: Option<Vec<Complex<f32>>>,
    band_history: crate::fft::bands::BandHistory,
}

impl FFTProcessor {
    /// Create a new FFTProcessor with the given FFT size.
    ///
    /// # Panics
    /// Panics if `fft_size` is not a power of two (rustfft requirement).
    pub fn new(fft_size: usize) -> Self {
        assert!(
            fft_size.is_power_of_two(),
            "FFT size must be a power of two, got {fft_size}"
        );

        let mut planner = RealFftPlanner::<f32>::new();

        // Create Hann window: 0.5 * (1 - cos(2*PI*i/(N-1)))
        let mut window = vec![0.0_f32; fft_size];
        for (i, w) in window.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (fft_size - 1) as f32).cos());
        }

        // Plan FFT forward transform
        let fft = planner.plan_fft_forward(fft_size);

        // Create pre-allocated buffers
        let input_buffer = fft.make_input_vec();
        let spectrum_buffer = fft.make_output_vec();

        Self {
            fft_size,
            _planner: planner,
            fft: Some(fft),
            window,
            input_buffer: Some(input_buffer),
            spectrum_buffer: Some(spectrum_buffer),
            band_history: crate::fft::bands::BandHistory::default(),
        }
    }

    /// Process audio samples and return the frequency spectrum.
    ///
    /// Applies Hann window to samples, executes real-to-complex FFT.
    /// Uses pre-allocated buffers — no allocations in this method.
    ///
    /// If `samples.len()` is less than `fft_size`, the remaining samples
    /// are zero-padded. Returns empty vec if samples is empty.
    pub fn process(&mut self, samples: &[f32]) -> Vec<Complex<f32>> {
        if samples.is_empty() {
            return Vec::new();
        }

        let fft = self.fft.as_mut().expect("FFT processor not initialized");
        let input_buffer = self.input_buffer.as_mut().expect("Input buffer not initialized");
        let spectrum_buffer = self.spectrum_buffer.as_mut().expect("Spectrum buffer not initialized");
        let window = &self.window;

        // Copy samples into input buffer
        let copy_len = samples.len().min(input_buffer.len());
        for (_, (s, src)) in input_buffer.iter_mut().zip(samples.iter()).take(copy_len).enumerate() {
            *s = *src;
        }
        // Zero-fill remaining
        for s in input_buffer.iter_mut().skip(copy_len) {
            *s = 0.0;
        }

        // Apply Hann window
        for (_, (s, w)) in input_buffer.iter_mut().zip(window.iter()).enumerate() {
            *s *= w;
        }

        // Execute FFT
        fft.process(input_buffer, spectrum_buffer).expect("FFT processing failed");

        // Normalize spectrum to ensure Parseval's theorem holds and bin values scale correctly
        let norm_factor = (self.fft_size as f32).sqrt();
        for val in spectrum_buffer.iter_mut() {
            val.re /= norm_factor;
            val.im /= norm_factor;
        }

        // Return cloned spectrum
        spectrum_buffer.clone()
    }

    /// Returns the FFT size used by this processor.
    pub fn fft_size(&self) -> usize {
        self.fft_size
    }

    /// Returns mutable reference to FFT size for reconfiguration.
    pub fn fft_size_mut(&mut self) -> &mut usize {
        &mut self.fft_size
    }

    /// Returns mutable reference to the band history state.
    pub fn band_history_mut(&mut self) -> &mut crate::fft::bands::BandHistory {
        &mut self.band_history
    }

    /// Process audio samples and return complete AudioFeatures.
    ///
    /// Combines FFT processing, band energy computation, and feature
    /// extraction in a single call. Returns AudioFeatures with bass,
    /// mid, treble, total_energy, spectral_flux (0.0), and beat (false).
    ///
    /// Use BeatDetector::detect() to update spectral_flux and beat fields.
    pub fn process_with_bands(
        &mut self,
        samples: &[f32],
        band_config: &crate::fft::bands::BandConfig,
    ) -> crate::fft::features::AudioFeatures {
        use crate::fft::bands::compute_band_energy;
        use crate::fft::features::AudioFeatures;

        let spectrum = self.process(samples);
        let bands = compute_band_energy(&spectrum, band_config, &mut self.band_history);
        AudioFeatures::from_band_energy(&bands)
    }
}



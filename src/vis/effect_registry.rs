use super::effect_trait::VisualEffect;
use crate::renderer::RenderConfig;
use crate::shaders::{ShaderFormat, Diagnostic, read_shader_source, load_shader_as_effect};
use crate::engine::state::EngineState;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

fn lock_safe<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, PartialEq)]
pub enum PresetSource {
    BuiltInEqualiser,
    BuiltInSpectrogram,
    File(PathBuf, ShaderFormat),
}

#[derive(Clone, Debug)]
pub struct PresetMetadata {
    pub name: String,
    pub source: PresetSource,
    pub diagnostic: Option<Diagnostic>,
}

pub struct EffectRegistry {
    pub presets: Vec<PresetMetadata>,
    pub cache: Vec<(String, Box<dyn VisualEffect>)>,
    pub active: usize,
    pub in_flight: Arc<Mutex<HashSet<String>>>,
}

impl EffectRegistry {
    pub fn new() -> Self {
        Self {
            presets: Vec::new(),
            cache: Vec::new(),
            active: 0,
            in_flight: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn register_builtin(&mut self, name: &str, source: PresetSource) {
        self.presets.push(PresetMetadata {
            name: name.to_string(),
            source,
            diagnostic: None,
        });
    }

    pub fn register_external(
        &mut self,
        name: String,
        path: PathBuf,
        format: ShaderFormat,
        diagnostic: Option<Diagnostic>,
    ) {
        self.presets.push(PresetMetadata {
            name,
            source: PresetSource::File(path, format),
            diagnostic,
        });
    }

    // Maintained for backward compatibility in tests or manual registration
    pub fn register(&mut self, effect: Box<dyn VisualEffect>) {
        let name = effect.name().to_string();
        // Since we are registering a pre-compiled effect, we add it to presets as a built-in placeholder
        // and insert it directly into the cache.
        let source = if name == "Equaliser Bars" {
            PresetSource::BuiltInEqualiser
        } else if name == "Spectrogram" {
            PresetSource::BuiltInSpectrogram
        } else {
            PresetSource::BuiltInEqualiser // fallback
        };
        self.presets.push(PresetMetadata {
            name: name.clone(),
            source,
            diagnostic: None,
        });
        self.cache.push((name, effect));
        if self.cache.len() > 10 {
            self.cache.remove(0);
        }
    }

    pub fn len(&self) -> usize {
        self.presets.len()
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active_name(&self) -> &str {
        if self.presets.is_empty() {
            ""
        } else {
            &self.presets[self.active % self.presets.len()].name
        }
    }

    pub fn activate(&mut self, index: usize) {
        if !self.presets.is_empty() {
            self.active = index % self.presets.len();
        }
    }

    pub fn get_or_compile_effect(
        &mut self,
        index: usize,
        device: &wgpu::Device,
        config: &RenderConfig,
    ) -> Result<&mut Box<dyn VisualEffect>, String> {
        if self.presets.is_empty() {
            return Err("No presets registered".to_string());
        }
        let idx = index % self.presets.len();
        let name = self.presets[idx].name.clone();

        // Check cache
        if let Some(pos) = self.cache.iter().position(|(n, _)| n == &name) {
            // Move to end (MRU)
            let item = self.cache.remove(pos);
            self.cache.push(item);
            return Ok(&mut self.cache.last_mut().expect("cache: non-empty — just inserted").1);
        }

        // Compile on-demand
        let effect: Box<dyn VisualEffect> = match &self.presets[idx].source {
            PresetSource::BuiltInEqualiser => {
                let mut eq = crate::vis:: equaliser_bars::EqualiserBarsEffect::new();
                eq.init(device, config);
                Box::new(eq)
            }
            PresetSource::BuiltInSpectrogram => {
                let mut spec = crate::vis::spectrogram::SpectrogramEffect::new();
                spec.init(device, config);
                Box::new(spec)
            }
            PresetSource::File(path, _format) => {
                let shader_source = read_shader_source(path)
                    .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
                let dynamic_effect = load_shader_as_effect(&shader_source, device, config)
                    .map_err(|e| format!("Failed to compile dynamic effect '{}': {}", name, e))?;
                Box::new(dynamic_effect)
            }
        };

        // Insert into cache
        self.cache.push((name.clone(), effect));
        if self.cache.len() > 10 {
            self.cache.remove(0); // Eject oldest
        }

        Ok(&mut self.cache.last_mut().expect("cache: non-empty — just inserted").1)
    }

    pub fn trigger_prefetch(
        self_arc: Arc<Mutex<Option<Self>>>,
        target_index: usize,
        device: Arc<wgpu::Device>,
        config: RenderConfig,
        state: Option<Arc<Mutex<EngineState>>>,
    ) {
        // 1. Lock registry to check cache and in-flight status
        let (name, source) = {
            let mut guard = lock_safe(&self_arc);
            if let Some(registry) = guard.as_mut() {
                if registry.presets.is_empty() {
                    return;
                }
                let idx = target_index % registry.presets.len();
                let name = registry.presets[idx].name.clone();

                // Check cache
                if registry.cache.iter().any(|(n, _)| n == &name) {
                    return;
                }

                // Check in-flight
                let mut in_flight_guard = lock_safe(&registry.in_flight);
                if in_flight_guard.contains(&name) {
                    return;
                }

                // Mark as in-flight
                in_flight_guard.insert(name.clone());
                (name, registry.presets[idx].source.clone())
            } else {
                return;
            }
        };

        // 2. Spawn thread to compile the preset in background
        let self_arc_clone = Arc::clone(&self_arc);
        std::thread::Builder::new()
            .name(format!("prefetch-{}", name))
            .spawn(move || {
                let effect_res: Result<Box<dyn VisualEffect>, String> = match &source {
                    PresetSource::BuiltInEqualiser => {
                        let mut eq = crate::vis::equaliser_bars::EqualiserBarsEffect::new();
                        eq.init(&device, &config);
                        Ok(Box::new(eq))
                    }
                    PresetSource::BuiltInSpectrogram => {
                        let mut spec = crate::vis::spectrogram::SpectrogramEffect::new();
                        spec.init(&device, &config);
                        Ok(Box::new(spec))
                    }
                    PresetSource::File(path, _format) => {
                        match read_shader_source(path) {
                            Ok(shader_source) => {
                                match load_shader_as_effect(&shader_source, &device, &config) {
                                    Ok(dynamic_effect) => Ok(Box::new(dynamic_effect)),
                                    Err(e) => Err(format!("Prefetch compile error: {}", e)),
                                }
                            }
                            Err(e) => Err(format!("Prefetch read error: {}", e)),
                        }
                    }
                };

                // Insert into cache and remove from in-flight
                let mut guard = lock_safe(&self_arc_clone);
                if let Some(registry) = guard.as_mut() {
                    lock_safe(&registry.in_flight).remove(&name);

                    if let Ok(effect) = effect_res {
                        // Ensure it wasn't compiled by another thread/path in the meantime
                        if !registry.cache.iter().any(|(n, _)| n == &name) {
                            registry.cache.push((name.clone(), effect));
                            if registry.cache.len() > 10 {
                                registry.cache.remove(0);
                            }
                            tracing::info!("Prefetched and cached preset: {}", name);
                        }
                    } else if let Err(e) = effect_res {
                        tracing::debug!("Prefetch compilation failed for '{}': {}", name, e);
                        let _ = crate::shaders::write_error_entry(&name, &e);
                        if let Some(ref state_arc) = state {
                            if let Ok(mut s) = state_arc.lock() {
                                s.last_hot_reload_error = Some(e.clone());
                                s.hot_reload_error_frames_remaining = 120;
                            }
                        }
                    }
                }
            })
            .unwrap();
    }

    pub fn init_all(&mut self, _device: &wgpu::Device, _config: &RenderConfig) {
        // Clearing the cache forces on-demand recompilation under the new configuration/resolution
        self.cache.clear();
    }

    pub fn find_by_name(&self, name: &str) -> Option<usize> {
        self.presets.iter().position(|p| p.name == name)
    }

    pub fn replace_at(&mut self, index: usize, effect: Box<dyn VisualEffect>) {
        if index < self.presets.len() {
            let name = self.presets[index].name.clone();
            if let Some(pos) = self.cache.iter().position(|(n, _)| n == &name) {
                self.cache.remove(pos);
            }
            self.cache.push((name, effect));
            if self.cache.len() > 10 {
                self.cache.remove(0);
            }
        }
    }

    pub fn remove_effect(&mut self, name: &str) -> Result<usize, String> {
        let idx = self.find_by_name(name)
            .ok_or_else(|| format!("Effect '{}' not found in registry for removal", name))?;

        self.presets.remove(idx);

        if let Some(pos) = self.cache.iter().position(|(n, _)| n == name) {
            self.cache.remove(pos);
        }

        if !self.presets.is_empty() {
            self.active = self.active % self.presets.len();
        } else {
            self.active = 0;
        }

        Ok(idx)
    }

    pub fn is_empty(&self) -> bool {
        self.presets.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyEffect {
        name: String,
    }

    impl VisualEffect for DummyEffect {
        fn name(&self) -> &str {
            &self.name
        }
        fn init(&mut self, _device: &wgpu::Device, _config: &RenderConfig) {}
        fn update(
            &mut self,
            _queue: &wgpu::Queue,
            _features: &crate::fft::features::AudioFeatures,
            _time: f32,
            _dt: f32,
            _resolution: (u32, u32),
        ) {}
        fn render(
            &self,
            _encoder: &mut wgpu::CommandEncoder,
            _target_view: &wgpu::TextureView,
            _intermediate_view: Option<&wgpu::TextureView>,
            _feedback_view: Option<&wgpu::TextureView>,
        ) {}
    }

    #[test]
    fn test_registry_lru_eviction() {
        let mut registry = EffectRegistry::new();
        assert_eq!(registry.cache.len(), 0);

        // Register 10 effects
        for i in 1..=10 {
            let name = format!("effect_{}", i);
            registry.register(Box::new(DummyEffect { name }));
        }
        assert_eq!(registry.cache.len(), 10);
        assert_eq!(registry.cache[0].0, "effect_1");

        // Register the 11th effect - should evict the first one
        registry.register(Box::new(DummyEffect { name: "effect_11".to_string() }));
        assert_eq!(registry.cache.len(), 10);
        assert_eq!(registry.cache[0].0, "effect_2");
        assert_eq!(registry.cache[9].0, "effect_11");
        assert!(!registry.cache.iter().any(|(name, _)| name == "effect_1"));
    }

    #[test]
    fn test_replace_at_updates_mru() {
        let mut registry = EffectRegistry::new();
        // Register 5 effects
        for i in 1..=5 {
            let name = format!("effect_{}", i);
            registry.register(Box::new(DummyEffect { name }));
        }
        assert_eq!(registry.cache.len(), 5);
        assert_eq!(registry.cache[0].0, "effect_1");

        // Replace/update effect_2 - it should move to the end of the cache (MRU)
        registry.replace_at(1, Box::new(DummyEffect { name: "effect_2".to_string() }));
        assert_eq!(registry.cache.len(), 5);
        assert_eq!(registry.cache[4].0, "effect_2");
        assert_eq!(registry.cache[0].0, "effect_1");
        assert_eq!(registry.cache[1].0, "effect_3");
    }

    #[test]
    fn test_remove_effect() {
        let mut registry = EffectRegistry::new();
        registry.register(Box::new(DummyEffect { name: "test_effect".to_string() }));
        assert_eq!(registry.cache.len(), 1);
        assert!(registry.cache.iter().any(|(name, _)| name == "test_effect"));
        
        let remove_res = registry.remove_effect("test_effect");
        assert!(remove_res.is_ok());
        assert_eq!(registry.cache.len(), 0);
        assert!(!registry.cache.iter().any(|(name, _)| name == "test_effect"));
    }
}

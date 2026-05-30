

use crate::renderer::RenderConfig;

pub struct RenderTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub width: u32,
    pub height: u32,
}

pub fn create_render_texture(device: &wgpu::Device, config: &RenderConfig) -> RenderTexture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Render Texture"),
        size: wgpu::Extent3d {
            width: config.width,
            height: config.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: config.texture_format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });

    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    RenderTexture {
        view,
        texture,
        format: config.texture_format,
        width: config.width,
        height: config.height,
    }
}

pub fn padded_bytes_per_row(width: u32, bytes_per_pixel: u32) -> (u32, u32) {
    let unpadded = width * bytes_per_pixel;
    let padding = (wgpu::COPY_BYTES_PER_ROW_ALIGNMENT
        - unpadded % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded + padding;
    (unpadded, padded)
}

pub fn create_readback_buffer(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (wgpu::Buffer, u32) {
    let bytes_per_pixel = 4;
    let (_, padded_bytes_per_row) = padded_bytes_per_row(width, bytes_per_pixel);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Readback Buffer"),
        size: padded_bytes_per_row as u64 * height as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    (buffer, padded_bytes_per_row)
}

pub struct AudioTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

pub fn f32_to_f16_bits(v: f32) -> u16 {
    let bits = v.to_bits() as u32;
    let sign = (bits >> 16) & 0x8000;
    let exp = (((bits >> 23) & 0xFF) as i32) - 127 + 15;
    let mantissa = (bits >> 13) & 0x3FF;
    if exp <= 0 {
        sign as u16
    } else if exp >= 31 {
        // Inf or NaN
        0x7C00 | sign as u16 | if mantissa != 0 { 0x200 } else { 0 }
    } else if exp >= 128 {
        // Overflow -> inf
        0x7C00 | sign as u16
    } else {
        (sign as u16) | ((exp as u16) << 10) | (mantissa as u16)
    }
}

pub fn create_audio_texture(device: &wgpu::Device) -> AudioTexture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Audio Texture"),
        size: wgpu::Extent3d {
            width: 512,
            height: 2,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    AudioTexture {
        texture,
        view,
        width: 512,
        height: 2,
    }
}

impl AudioTexture {
    pub fn write_audio_data(
        &self,
        queue: &wgpu::Queue,
        fft_bins: &[f32; 512],
        waveform: &[f32; 512],
    ) {
        // Convert f32 -> f16 bits manually (half crate f16 doesn't impl bytemuck)
        // 512 pixels x 4 channels x 2 bytes (f16) = 4096 bytes per row, 2 rows
        let mut data = [0u8; 8192];
        for i in 0..512 {
            let fft_f16 = f32_to_f16_bits(fft_bins[i]);
            for ch in 0..4 {
                let base = (i * 4 + ch) * 2;
                data[base] = fft_f16 as u8;
                data[base + 1] = (fft_f16 >> 8) as u8;
            }
            let wave_val = waveform[i] * 0.5 + 0.5;
            let wave_f16 = f32_to_f16_bits(wave_val);
            for ch in 0..4 {
                let base = ((512 + i) * 4 + ch) * 2;
                data[base] = wave_f16 as u8;
                data[base + 1] = (wave_f16 >> 8) as u8;
            }
        }

        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(512 * 8),
                rows_per_image: Some(2),
            },
            wgpu::Extent3d {
                width: 512,
                height: 2,
                depth_or_array_layers: 1,
            },
        );
    }
}

pub fn copy_texture_to_readback_buffer(
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    buffer: &wgpu::Buffer,
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
) {
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_waveform_mapping() {
        // Silence (0.0) -> mapped to 0.5
        let silence = 0.0f32;
        let mapped_silence = silence * 0.5 + 0.5;
        assert_eq!(mapped_silence, 0.5);

        // Max peak (1.0) -> mapped to 1.0
        let max_peak = 1.0f32;
        let mapped_max = max_peak * 0.5 + 0.5;
        assert_eq!(mapped_max, 1.0);

        // Min peak (-1.0) -> mapped to 0.0
        let min_peak = -1.0f32;
        let mapped_min = min_peak * 0.5 + 0.5;
        assert_eq!(mapped_min, 0.0);

        // Verify conversion bits for mapped values
        let bits_half = f32_to_f16_bits(0.5);
        assert_eq!(bits_half, 0x3800);

        let bits_one = f32_to_f16_bits(1.0);
        assert_eq!(bits_one, 0x3C00);

        let bits_zero = f32_to_f16_bits(0.0);
        assert_eq!(bits_zero, 0);
    }
}


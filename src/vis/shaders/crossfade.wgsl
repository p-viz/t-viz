struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var old_tex: texture_2d<f32>;
@group(0) @binding(1) var new_tex: texture_2d<f32>;
@group(0) @binding(2) var sampler_: sampler;
@group(0) @binding(3) var<uniform> transition: f32;

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let old_color = textureSample(old_tex, sampler_, in.uv);
    let new_color = textureSample(new_tex, sampler_, in.uv);
    return mix(old_color, new_color, transition);
}

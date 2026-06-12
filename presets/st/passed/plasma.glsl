// Terminal Audio Visualizer — Plasma Effect
// Ported from the built-in WGSL plasma shader for Shadertoy compatibility.
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    float speed = 1.0 + u_bass * 2.0;
    float t = iTime * speed;

    vec2 uv = (fragCoord / iResolution.xy) * 2.0 - 1.0;
    float v1 = sin(uv.x * 4.0 + t);
    float v2 = sin(uv.y * 3.0 + t * 0.7 + 1.0);
    float v3 = sin((uv.x + uv.y) * 5.0 + t * 1.2);
    float v4 = sin(sqrt(uv.x * uv.x + uv.y * uv.y) * 6.0 - t * 0.5);

    float color_val = (v1 + v2 + v3 + v4) * 0.5 + 0.5;
    float r = sin(color_val * 6.283 + 0.0 + u_mid * 3.0) * 0.5 + 0.5;
    float g = sin(color_val * 6.283 + 2.094 + u_treble * 2.0) * 0.5 + 0.5;
    float b = sin(color_val * 6.283 + 4.188 + u_bass * 4.0) * 0.5 + 0.5;

    float beat_glow = (u_beat > 0) ? 1.5 : 1.0;
    fragColor = vec4(r * beat_glow, g * beat_glow, b * beat_glow, 1.0);
}

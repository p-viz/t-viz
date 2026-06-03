// Terminal Audio Visualizer — Tunnel Effect
// Ported from the built-in WGSL tunnel shader for Shadertoy compatibility.
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = (fragCoord / iResolution.xy) * 2.0 - 1.0;
    float aspect = iResolution.x / iResolution.y;
    uv.x *= aspect;

    float dist = length(uv);
    float angle = atan(uv.y, uv.x);

    float tunnel_dist = dist + iTime * (0.3 + u_bass * 0.5);
    float bands = sin(tunnel_dist * 20.0) * 0.5 + 0.5;
    float spin = sin(angle * 4.0 + iTime * (0.5 + u_mid * 0.3)) * 0.5 + 0.5;

    float r = bands * (1.0 + u_treble);
    float g = spin * (1.0 + u_bass);
    float b = (bands + spin) * 0.5 * (1.0 + u_mid);

    float vignette = 1.0 - dist * 0.5;
    vec3 color = vec3(r, g, b) * vignette;

    if (u_beat > 0) {
        color *= 1.5;
    }

    fragColor = vec4(color, 1.0);
}

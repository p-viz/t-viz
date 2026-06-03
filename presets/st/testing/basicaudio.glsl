// --- AUDIO HELPER: Computes audio value for each bin [0..1]
float getAudio(float bin) {
    // Sample along x axis of iChannel0, y=0.25 is bass, y=0.75 is treble
    return texture(iChannel0, vec2(bin, 0.25)).x;
}

// --- ORIGINAL RAYMARCH CODE for background
vec4 backgroundTube(vec2 I) {
    float z = 0.0;
    float d = 0.0;
    float t = iTime;
    vec4 O = vec4(0.0);
    for(float i = 0.0; i < 20.0; i++) {
        vec3 p = z * normalize(vec3(I + I, 0.0) - iResolution.xyx) + 0.1;
        p = vec3(
            atan(p.z + 9.0, p.x + 0.1) * 2.0,
            0.6 * p.y + t + t,
            length(p.xz) - 3.0
        );
        for(float dd = 1.0; dd < 8.0; dd++)
            p += sin(p.yzx * dd + t + 0.5 * i) / dd;
        z += d = 0.4 * length(vec4(0.3 * cos(p) - 0.3, p.z));
        O += (1.0 + cos(p.y + i * 0.4 + vec4(6, 1, 2, 0))) / d;
    }
    O = tanh(O * O / 6000.0);
    return O;
}

// --- WIRE RENDERING: Draws a thin circle for each audio bin
float drawWire(vec2 uv, vec2 center, float radius, float thickness) {
    float dist = abs(length(uv - center) - radius);
    // Returns a value 1.0 at the wire, fades out quickly
    return smoothstep(thickness, 0.0, dist);
}

void mainImage(out vec4 fragColor, in vec2 fragCoord)
{
    vec2 I = fragCoord;
    vec2 uv = (fragCoord / iResolution.xy) * 2.0 - 1.0;
    uv.x *= iResolution.x / iResolution.y;

    // --- 1. BACKGROUND ---
    vec4 bg = backgroundTube(I);

    // --- 2. AUDIO-REACTIVE WIREFRAMES ---
    vec3 wireColor = vec3(0.2, 0.8, 1.0);
    float wireAlpha = 0.0;

    // Draw several wire circles (or use lines/spirals if you wish)
    for(int i=0; i<8; i++) {
        float bin = float(i) / 8.0;
        float a = bin * 6.2831 + iTime * 0.15; // angle
        float audio = getAudio(bin);
        // Radius pulses with audio, base radius 0.3
        float r = 0.3 + 0.15 * audio + 0.1 * sin(iTime + bin * 7.0);

        // Center at (0,0), circle
        float wire = drawWire(uv, vec2(0,0), r, 0.01 + 0.008 * audio);
        // Color shifts with audio
        vec3 col = 0.7 * wireColor + 0.5 * audio * vec3(1.0,0.3,1.0+bin);
        wireAlpha += wire * (0.5 + 0.5 * audio);
        bg.rgb = mix(bg.rgb, col, wire * (0.25 + 0.35 * audio));
    }

    // --- 3. OUTPUT ---
    fragColor = vec4(bg.rgb, 1.0);
}
// --- Palette Function for Vibrant Colors ---
vec3 palette(float t) {
    vec3 a = vec3(0.5, 0.5, 0.5);
    vec3 b = vec3(0.5, 0.5, 0.5);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.3, 0.2, 0.5); // Dreamy colors
    return a + b * cos(6.28318 * (c * t + d));
}

// --- Function to Draw Rings ---
float drawRing(vec2 uv, vec2 center, float radius, float thickness) {
    float d = length(uv - center) - radius;
    return smoothstep(thickness, 0.0, abs(d));
}

// --- Text Drawing Function for "AJL" ---
float drawText(vec2 uv, vec2 pos, float size, vec2 offset, vec2 aspect) {
    uv = (uv - pos) * size;       // Scale and position text
    uv.x *= aspect.x / aspect.y; // Adjust for screen aspect ratio
    vec2 d = abs(uv - offset);   // Letter structure
    float bar = max(d.x, d.y) - 0.1;
    return smoothstep(0.01, 0.0, bar);
}

float drawAJL(vec2 uv, vec2 aspect) {
    float ajl = 0.0;

    // "A"
    ajl += drawText(uv, vec2(-0.4, 0.0), 10.0, vec2(0.2, 0.2), aspect); // Main shape
    ajl += drawText(uv, vec2(-0.4, 0.0), 10.0, vec2(-0.2, 0.2), aspect); // Left edge
    ajl += drawText(uv, vec2(-0.4, 0.0), 10.0, vec2(0.0, -0.2), aspect); // Center

    // "J"
    ajl += drawText(uv, vec2(0.0, 0.0), 10.0, vec2(0.0, 0.2), aspect);   // Top bar
    ajl += drawText(uv, vec2(0.0, -0.2), 10.0, vec2(0.2, -0.5), aspect); // Hook

    // "L"
    ajl += drawText(uv, vec2(0.4, -0.1), 10.0, vec2(-0.1, 0.2), aspect); // Top bar
    ajl += drawText(uv, vec2(0.4, -0.3), 10.0, vec2(-0.1, -0.2), aspect); // Base

    return ajl;
}

// --- Fractal Background Shader ---
vec3 fractalShader(vec2 uv, float audio, float time) {
    vec2 uv0 = uv;
    vec3 finalColor = vec3(0.0);

    // Apply shake effect
    float shakeIntensity = audio * 0.05;
    uv += vec2(sin(time * 10.0) * shakeIntensity, cos(time * 15.0) * shakeIntensity);

    // Apply rotation
    float angle = time * 0.2 + audio * 0.5;
    float cosA = cos(angle);
    float sinA = sin(angle);
    uv = mat2(cosA, -sinA, sinA, cosA) * uv;

    for (float i = 0.0; i < 6.0; i++) {
        uv = fract(uv * 1.5 + audio * 0.2) - 0.5;
        float d = length(uv) * exp(-length(uv0) * 1.2);
        vec3 col = palette(length(uv0) + i * 0.4 + time * 0.4 + audio * 0.5);
        d = sin(d * 8.0 + time * 2.0) / 8.0;
        d = abs(d);
        d = pow(0.01 / d, 1.4);
        finalColor += col * d;
    }

    return finalColor;
}

// --- Main Shader ---
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = (fragCoord * 2.0 - iResolution.xy) / iResolution.y;
    vec2 aspect = iResolution.xy / min(iResolution.x, iResolution.y);

    // Sample audio data
    float audioL = texture(iChannel0, vec2(0.1, 0.5)).r;
    float audioH = texture(iChannel0, vec2(0.9, 0.5)).r;
    float audio = mix(audioL, audioH, 0.5);

    // Background fractals
    vec3 fractal = fractalShader(uv, audio, iTime);

    // Persistent text "AJL"
    float ajl = drawAJL(uv, aspect);
    vec3 textColor = palette(iTime * 0.2 + audio * 2.0);
    vec3 text = vec3(ajl) * textColor;

    // Audio-reactive rings
    vec3 rings = vec3(0.0);
    for (float i = 0.0; i < 5.0; i++) {
        // Add synchronized shake to rings
        vec2 ringShake = vec2(sin(iTime * 5.0 + i) * audio * 0.05, cos(iTime * 5.0 + i) * audio * 0.05);
        float radius = 0.2 + i * 0.1 + audio * 0.2 * sin(iTime + i);
        float thickness = 0.02 + 0.01 * audio;
        rings += palette(i + iTime * 0.3) * drawRing(uv + ringShake, vec2(0.0, 0.0), radius, thickness);
    }

    // Combine everything
    vec3 finalColor = fractal + rings;
    finalColor = mix(finalColor, text, ajl);

    fragColor = vec4(finalColor, 1.0);
}

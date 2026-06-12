/*{
  "CATEGORIES": [
    "Generator",
    "Audio Reactive"
  ],
  "DESCRIPTION": "Slow moving horizontal waveform lines for electronic music performance backgrounds.",
  "INPUTS": [
    {
      "NAME": "waveAmplitude",
      "TYPE": "float",
      "DEFAULT": 0.08,
      "MIN": 0.0,
      "MAX": 0.3
    },
    {
      "NAME": "frequency",
      "TYPE": "float",
      "DEFAULT": 3.0,
      "MIN": 0.2,
      "MAX": 12.0
    },
    {
      "NAME": "lineCount",
      "TYPE": "float",
      "DEFAULT": 8.0,
      "MIN": 1.0,
      "MAX": 24.0
    },
    {
      "NAME": "glow",
      "TYPE": "float",
      "DEFAULT": 0.04,
      "MIN": 0.001,
      "MAX": 0.15
    },
    {
      "NAME": "audioLevel",
      "TYPE": "float",
      "DEFAULT": 0.0,
      "MIN": 0.0,
      "MAX": 1.0
    }
  ]
}*/

#define MAX_LINES 32

float waveform(vec2 uv, float yCenter, float amp, float freq, float phase, float thickness) {
    float wave =
        sin((uv.x * freq + phase) * 6.2831853) * amp +
        sin((uv.x * freq * 1.73 - phase * 0.7) * 6.2831853) * amp * 0.35;

    float y = yCenter + wave;
    float d = abs(uv.y - y);

    return exp(-d * d / thickness);
}

void main() {
    vec2 uv = gl_FragCoord.xy / RENDERSIZE.xy;

    // Aspect compensation for stable horizontal motion
    float aspect = RENDERSIZE.x / RENDERSIZE.y;
    uv.x *= aspect;

    float count = clamp(lineCount, 1.0, float(MAX_LINES));
    float audio = clamp(audioLevel, 0.0, 1.0);

    float amp = waveAmplitude * (1.0 + audio * 1.8);
    float glowSize = max(glow, 0.001) * (1.0 + audio * 1.2);

    vec3 color = vec3(0.0);

    for (int i = 0; i < MAX_LINES; i++) {
        float fi = float(i);

        if (fi >= count) {
            break;
        }

        float t = count <= 1.0 ? 0.5 : fi / (count - 1.0);
        float yCenter = mix(0.12, 0.88, t);

        // Slightly different motion per line
        float phase = TIME * (0.06 + fi * 0.006) + fi * 0.37;

        float thickness = glowSize * glowSize;
        float line = waveform(
            uv,
            yCenter,
            amp * (0.65 + 0.35 * sin(fi * 1.7 + TIME * 0.2)),
            frequency * (0.8 + fi * 0.035),
            phase,
            thickness
        );

        // Fine bright core
        float core = waveform(
            uv,
            yCenter,
            amp,
            frequency * (0.8 + fi * 0.035),
            phase,
            thickness * 0.12
        );

        vec3 lineColor = mix(
            vec3(0.1, 0.45, 1.0),
            vec3(0.95, 0.25, 1.0),
            t
        );

        lineColor += vec3(0.1, 0.8, 1.0) * audio * 0.8;

        color += lineColor * line * (0.35 + audio * 0.55);
        color += vec3(1.0) * core * (0.65 + audio * 1.25);
    }

    // Dark blue-purple stage background
    vec3 bg = vec3(0.005, 0.007, 0.025);
    bg += vec3(0.02, 0.0, 0.05) * (1.0 - uv.y);

    color += bg;

    // Subtle scanline texture
    float scan = 0.96 + 0.04 * sin(gl_FragCoord.y * 2.2);
    color *= scan;

    // Soft vignette
    vec2 p = gl_FragCoord.xy / RENDERSIZE.xy - 0.5;
    float vignette = smoothstep(0.85, 0.25, length(p));
    color *= vignette;

    gl_FragColor = vec4(color, 1.0);
}
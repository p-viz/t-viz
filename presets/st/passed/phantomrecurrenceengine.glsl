// PRE visualizer - particles only
// iChannel0 = Keyboard
// iChannel1 = Microphone (preferred) or Sound
//
// Keys:
//   Space = burst
//   J     = phantom jump boost
//   M     = motion boost
//
// Mic affects brightness/size/spread only.
// Mic does NOT affect particle speed.

float hash11(float p)
{
    p = fract(p * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return fract(p);
}

vec2 hash21(float p)
{
    vec3 p3 = fract(vec3(p) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

vec3 rainbow(float t)
{
    return 0.5 + 0.5 * cos(6.28318 * (t + vec3(0.0, 0.12, 0.24)));
}

float keyDown(int keyCode)
{
    return texture(iChannel0, vec2((float(keyCode) + 0.5) / 256.0, 0.25)).x;
}

float audioLevel()
{
    float a = 0.0;
    a += texture(iChannel1, vec2(0.01, 0.25)).x;
    a += texture(iChannel1, vec2(0.03, 0.25)).x;
    a += texture(iChannel1, vec2(0.06, 0.25)).x;
    a += texture(iChannel1, vec2(0.10, 0.25)).x;
    a += texture(iChannel1, vec2(0.18, 0.25)).x;
    return a / 5.0;
}

vec2 pointPos(float id, float gen, float t, float burst, float jumpBoost, float motionBoost, float mic)
{
    float seed = id * 17.13 + gen * 31.7;

    // Speed depends only on time/gen/motionBoost, never mic.
    float baseAngle = seed * 0.37 + t * (0.15 + 0.03 * gen + 0.25 * motionBoost);
    float radius = 0.18 + 0.08 * gen + 0.08 * hash11(seed + 1.0);

    vec2 p = vec2(cos(baseAngle), sin(baseAngle * (1.2 + 0.15 * sin(seed)))) * radius;

    // Motion/wobble depends only on time/gen, never mic.
    p += 0.12 * vec2(
        sin(t * (0.7 + 0.1 * gen) + seed),
        cos(t * (0.9 + 0.07 * gen) + seed * 1.7)
    );

    // Mic affects only overall spread, not velocity.
    p *= 1.0 + 0.8 * mic + 0.5 * burst;

    // Phantom relocation timing also independent of mic.
    float phase = fract(t * (0.08 + 0.02 * hash11(seed + 9.0)) + hash11(seed + 4.0));
    float jumpGate = smoothstep(0.965 - 0.08 * jumpBoost, 0.995, phase);

    // Mic can affect destination extent, but not how fast particles move.
    vec2 addr = (hash21(seed + floor(t * 0.6) * 13.0) - 0.5) * (1.6 + 1.0 * mic);
    p = mix(p, addr, jumpGate);

    return p;
}

void mainImage(out vec4 fragColor, in vec2 fragCoord)
{
    vec2 uv = (2.0 * fragCoord - iResolution.xy) / iResolution.y;
    float t = iTime;

    float kSpace = keyDown(32);
    float kJ     = keyDown(74);
    float kM     = keyDown(77);

    float mic = audioLevel();

    float burst       = clamp(kSpace * 1.0, 0.0, 2.0);
    float jumpBoost   = clamp(kJ * 1.0, 0.0, 2.0);
    float motionBoost = clamp(kM * 1.0, 0.0, 2.0);

    vec3 col = vec3(0.006, 0.010, 0.018);
    col += vec3(0.02, 0.03, 0.06) * exp(-2.0 * length(uv));

    vec2 guv = uv * 16.0;
    vec2 g = abs(fract(guv - 0.5) - 0.5) / fwidth(guv);
    float grid = 1.0 - min(min(g.x, g.y), 1.0);
    col += vec3(0.03, 0.05, 0.08) * grid * 0.10;

    const int GENS = 7;
    const int PER_GEN = 10;

    for (int gen = 0; gen < GENS; gen++)
    {
        vec3 gcol = rainbow(float(gen) / 7.0);

        for (int i = 0; i < PER_GEN; i++)
        {
            float id = float(gen * 100 + i);
            vec2 p = pointPos(id, float(gen), t, burst, jumpBoost, motionBoost, mic);

            float d = length(uv - p);

            // Mic affects visual intensity/size only.
            float size = 0.010 + 0.010 * burst + 0.012 * mic;

            float glow = exp(-d * d / max(size * size, 1e-5));
            float core = exp(-d * d / max(0.15 * size * size, 1e-5));

            col += gcol * glow * (0.65 + 1.6 * mic);
            col += vec3(1.0) * core * 0.12;
        }
    }

    col = 1.0 - exp(-col);

    float vig = smoothstep(1.4, 0.15, length(uv));
    col *= vig;

    col = pow(col, vec3(0.92));

    fragColor = vec4(col, 1.0);
}
/*{
  "CATEGORIES": [
    "Generator",
    "Audio Reactive",
    "Waveform",
    "Visualizer"
  ],
  "DESCRIPTION": "Rich audio reactive waveform shader inspired by oscilloscope and sound visualization video. Thick glowing waveform ribbons, spectrum reactive turbulence, particles and energy field for MadMapper.",
  "INPUTS": [
    {
      "NAME": "audioLevel",
      "TYPE": "float",
      "DEFAULT": 0.25,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "bass",
      "TYPE": "float",
      "DEFAULT": 0.20,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "mid",
      "TYPE": "float",
      "DEFAULT": 0.20,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "treble",
      "TYPE": "float",
      "DEFAULT": 0.20,
      "MIN": 0.0,
      "MAX": 1.0
    },

    {
      "NAME": "visualMode",
      "TYPE": "long",
      "DEFAULT": 1,
      "VALUES": [0, 1, 2, 3],
      "LABELS": ["Clean Ribbon", "Electric Wave", "Spectral Field", "Dense Storm"]
    },

    {
      "NAME": "waveAmplitude",
      "TYPE": "float",
      "DEFAULT": 0.38,
      "MIN": 0.0,
      "MAX": 1.5
    },
    {
      "NAME": "waveThickness",
      "TYPE": "float",
      "DEFAULT": 0.045,
      "MIN": 0.002,
      "MAX": 0.20
    },
    {
      "NAME": "waveComplexity",
      "TYPE": "float",
      "DEFAULT": 0.65,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "layerCount",
      "TYPE": "long",
      "DEFAULT": 5,
      "MIN": 1,
      "MAX": 8
    },
    {
      "NAME": "horizontalSpeed",
      "TYPE": "float",
      "DEFAULT": 0.45,
      "MIN": -3.0,
      "MAX": 3.0
    },
    {
      "NAME": "turbulence",
      "TYPE": "float",
      "DEFAULT": 0.45,
      "MIN": 0.0,
      "MAX": 2.0
    },
    {
      "NAME": "electricJitter",
      "TYPE": "float",
      "DEFAULT": 0.45,
      "MIN": 0.0,
      "MAX": 2.0
    },
    {
      "NAME": "glowAmount",
      "TYPE": "float",
      "DEFAULT": 1.8,
      "MIN": 0.0,
      "MAX": 6.0
    },
    {
      "NAME": "particleAmount",
      "TYPE": "float",
      "DEFAULT": 0.35,
      "MIN": 0.0,
      "MAX": 2.0
    },
    {
      "NAME": "energyField",
      "TYPE": "float",
      "DEFAULT": 0.55,
      "MIN": 0.0,
      "MAX": 2.0
    },
    {
      "NAME": "fillPower",
      "TYPE": "float",
      "DEFAULT": 0.35,
      "MIN": 0.0,
      "MAX": 1.0
    },

    {
      "NAME": "centerY",
      "TYPE": "float",
      "DEFAULT": 0.50,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "verticalSpread",
      "TYPE": "float",
      "DEFAULT": 0.26,
      "MIN": 0.0,
      "MAX": 0.8
    },
    {
      "NAME": "mirrorWave",
      "TYPE": "bool",
      "DEFAULT": true
    },
    {
      "NAME": "showBaseline",
      "TYPE": "bool",
      "DEFAULT": true
    },

    {
      "NAME": "colorMode",
      "TYPE": "long",
      "DEFAULT": 3,
      "VALUES": [0, 1, 2, 3, 4],
      "LABELS": ["Monochrome", "Cold Blue", "Warm Amber", "Neon Prism", "Red Cyan"]
    },
    {
      "NAME": "hueShift",
      "TYPE": "float",
      "DEFAULT": 0.56,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "saturation",
      "TYPE": "float",
      "DEFAULT": 1.0,
      "MIN": 0.0,
      "MAX": 2.0
    },
    {
      "NAME": "brightness",
      "TYPE": "float",
      "DEFAULT": 1.35,
      "MIN": 0.0,
      "MAX": 5.0
    },
    {
      "NAME": "contrast",
      "TYPE": "float",
      "DEFAULT": 1.45,
      "MIN": 0.1,
      "MAX": 4.0
    },
    {
      "NAME": "backgroundNoise",
      "TYPE": "float",
      "DEFAULT": 0.14,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "vignette",
      "TYPE": "float",
      "DEFAULT": 0.35,
      "MIN": 0.0,
      "MAX": 1.2
    },
    {
      "NAME": "invert",
      "TYPE": "bool",
      "DEFAULT": false
    }
  ]
}*/

#ifdef GL_ES
precision mediump float;
#endif

#define PI 3.14159265359

// ------------------------------------------------------------
// Utility
// ------------------------------------------------------------

float hash(float n)
{
    return fract(sin(n) * 43758.5453123);
}

float hash21(vec2 p)
{
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float noise(vec2 p)
{
    vec2 i = floor(p);
    vec2 f = fract(p);

    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));

    vec2 u = f * f * (3.0 - 2.0 * f);

    return mix(a, b, u.x)
         + (c - a) * u.y * (1.0 - u.x)
         + (d - b) * u.x * u.y;
}

float fbm(vec2 p)
{
    float v = 0.0;
    float a = 0.5;

    for (int i = 0; i < 5; i++)
    {
        v += a * noise(p);
        p *= 2.02;
        a *= 0.5;
    }

    return v;
}

vec3 hsv2rgb(vec3 c)
{
    vec3 p = abs(fract(c.xxx + vec3(0.0, 0.6666667, 0.3333333)) * 6.0 - 3.0);
    return c.z * mix(vec3(1.0), clamp(p - 1.0, 0.0, 1.0), c.y);
}

float softLine(float y, float targetY, float width)
{
    float d = abs(y - targetY);
    return smoothstep(width, 0.0, d);
}

float ribbon(float y, float targetY, float width, float softness)
{
    float d = abs(y - targetY);
    float core = smoothstep(width, 0.0, d);
    float halo = smoothstep(width * softness, 0.0, d);
    return core + halo * 0.35;
}

// ------------------------------------------------------------
// Rich procedural waveform
// ------------------------------------------------------------

float waveCore(float x, float t, float phase, float lo, float mi, float hi, float complexity, float jitter)
{
    float w = 0.0;

    float slow  = sin(x *  5.0 + t * 0.70 + phase);
    float mid1  = sin(x * 11.0 - t * 1.10 + phase * 1.3);
    float mid2  = sin(x * 23.0 + t * 1.70 + phase * 2.1);
    float fast1 = sin(x * 47.0 - t * 3.20 + phase * 0.7);
    float fast2 = sin(x * 93.0 + t * 5.60 + phase * 1.9);

    float n1 = fbm(vec2(x * 2.4 + phase, t * 0.20));
    float n2 = fbm(vec2(x * 7.5 - phase, t * 0.45));
    float n3 = fbm(vec2(x * 18.0 + phase * 2.0, t * 0.80));

    w += slow  * (0.55 + lo * 0.85);
    w += mid1  * (0.24 + mi * 0.50) * complexity;
    w += mid2  * (0.15 + mi * 0.35) * complexity;
    w += fast1 * (0.08 + hi * 0.45) * complexity;
    w += fast2 * (0.04 + hi * 0.35) * jitter;

    w += (n1 - 0.5) * 0.75 * complexity;
    w += (n2 - 0.5) * 0.35 * complexity;
    w += (n3 - 0.5) * 0.20 * hi * jitter;

    return w;
}

float steppedWave(float x, float t, float source)
{
    float steps = 80.0;
    float sx = floor(x * steps) / steps;
    float q = floor(source * 18.0) / 18.0;
    float tick = step(0.82, hash(floor(sx * 180.0 + t * 12.0)));
    return mix(source, q + tick * 0.06, 0.45);
}

// ------------------------------------------------------------
// Particle field around waveform
// ------------------------------------------------------------

float particles(vec2 uv, float t, float energy, float hi, float amount)
{
    vec2 grid = vec2(160.0, 70.0);
    vec2 id = floor(uv * grid);
    vec2 gv = fract(uv * grid) - 0.5;

    float rnd = hash21(id);
    float twinkle = sin(t * (2.0 + rnd * 7.0) + rnd * 20.0) * 0.5 + 0.5;

    float active = smoothstep(0.82 - energy * 0.25, 1.0, rnd);
    float d = length(gv);
    float dotShape = smoothstep(0.08 + hi * 0.03, 0.0, d);

    return dotShape * active * twinkle * amount;
}

// ------------------------------------------------------------
// Color
// ------------------------------------------------------------

vec3 colorize(float v, vec2 uv, float energy)
{
    vec3 col = vec3(v);

    if (colorMode == 0)
    {
        col = vec3(v);
    }
    else if (colorMode == 1)
    {
        vec3 c = vec3(0.45, 0.72, 1.0);
        col = mix(vec3(v), v * c, saturation);
    }
    else if (colorMode == 2)
    {
        vec3 c = vec3(1.0, 0.70, 0.34);
        col = mix(vec3(v), v * c, saturation);
    }
    else if (colorMode == 3)
    {
        float h = fract(hueShift + uv.x * 0.15 + uv.y * 0.20 + TIME * 0.035 + energy * 0.08);
        col = hsv2rgb(vec3(h, saturation, v));
    }
    else
    {
        vec3 red = vec3(1.0, 0.18, 0.10);
        vec3 cyan = vec3(0.15, 0.85, 1.0);
        float m = smoothstep(0.0, 1.0, uv.x + sin(TIME * 0.4) * 0.15);
        col = v * mix(red, cyan, m);
        col = mix(vec3(v), col, saturation);
    }

    return col;
}

// ------------------------------------------------------------
// Main
// ------------------------------------------------------------

void main()
{
    vec2 uv = gl_FragCoord.xy / RENDERSIZE.xy;

    // 16:9 안정화
    vec2 p = uv - 0.5;
    p.x *= RENDERSIZE.x / RENDERSIZE.y;
    p.x /= 1.7777778;

    float t = TIME;

    float a  = clamp(audioLevel, 0.0, 1.0);
    float lo = clamp(bass, 0.0, 1.0);
    float mi = clamp(mid, 0.0, 1.0);
    float hi = clamp(treble, 0.0, 1.0);

    float energy = clamp(a * 0.55 + lo * 0.25 + mi * 0.25 + hi * 0.25, 0.0, 1.5);

    float speedT = t * horizontalSpeed;
    float x = uv.x;

    // 오디오에 따라 전체 파형 강도 증가
    float amp = waveAmplitude * (0.35 + energy * 1.7);
    float thick = waveThickness * (0.75 + energy * 1.15 + lo * 0.55);
    float comp = waveComplexity * (0.45 + mi * 1.25);
    float jit = electricJitter * (0.25 + hi * 1.8);

    float image = 0.0;
    float glow = 0.0;
    float field = 0.0;

    // 시각 모드별 성격
    float modeComplex = 1.0;
    float modeJitter = 1.0;
    float modeField = 1.0;

    if (visualMode == 0)
    {
        modeComplex = 0.65;
        modeJitter = 0.35;
        modeField = 0.45;
    }
    else if (visualMode == 1)
    {
        modeComplex = 1.0;
        modeJitter = 1.1;
        modeField = 0.8;
    }
    else if (visualMode == 2)
    {
        modeComplex = 1.25;
        modeJitter = 0.9;
        modeField = 1.35;
    }
    else
    {
        modeComplex = 1.55;
        modeJitter = 1.6;
        modeField = 1.8;
    }

    // 중심 기준선
    if (showBaseline)
    {
        image += softLine(uv.y, centerY, 0.0015) * 0.45;
        glow += softLine(uv.y, centerY, 0.015) * 0.12;
    }

    // 다중 파형 레이어
    for (int i = 0; i < 8; i++)
    {
        if (i >= layerCount) break;

        float fi = float(i);
        float normalized = 0.0;
        if (layerCount > 1)
        {
            normalized = (fi / float(layerCount - 1)) - 0.5;
        }

        float phase = fi * 1.71;
        float layerOffset = normalized * verticalSpread;

        float localX = x + speedT * (0.15 + fi * 0.025);
        float localAmp = amp * (1.0 - fi * 0.045);
        float localThick = thick * (1.0 - fi * 0.045);

        float w = waveCore(
            localX,
            t * (0.8 + fi * 0.05),
            phase,
            lo,
            mi,
            hi,
            comp * modeComplex,
            jit * modeJitter
        );

        // 영상 같은 계단형 / 전기적 파형
        float stepped = steppedWave(localX, t, w);
        w = mix(w, stepped, 0.25 + hi * 0.35);

        // 스펙트럼 반응형 난류
        float turb = fbm(vec2(localX * (3.0 + comp * 10.0), t * 0.35 + phase));
        w += (turb - 0.5) * turbulence * energy * 0.8;

        w *= localAmp * 0.28;

        float y = centerY + layerOffset + w;

        // 메인 리본
        float r = ribbon(uv.y, y, localThick, 5.5 + glowAmount * 4.0);
        float core = softLine(uv.y, y, localThick * 0.45);

        // 미러 파형
        float rMirror = 0.0;
        float coreMirror = 0.0;

        if (mirrorWave)
        {
            float ym = centerY + layerOffset - w;
            rMirror = ribbon(uv.y, ym, localThick * 0.72, 4.5 + glowAmount * 3.0);
            coreMirror = softLine(uv.y, ym, localThick * 0.35);
        }

        // 라인 중심부와 외곽 글로우 분리
        float layerBright = 1.0 - fi * 0.065;
        image += (core + coreMirror) * layerBright * (1.1 + energy * 1.5);
        glow += (r + rMirror) * layerBright * glowAmount * 0.32;

        // 파형 안쪽을 채워서 선이 아니라 덩어리처럼 보이게 함
        if (fillPower > 0.001)
        {
            float fillArea = smoothstep(localThick * 9.0, 0.0, abs(uv.y - y));
            if (mirrorWave)
            {
                float ym2 = centerY + layerOffset - w;
                fillArea = max(fillArea, smoothstep(localThick * 8.0, 0.0, abs(uv.y - ym2)));
            }

            image += fillArea * fillPower * 0.23 * (0.4 + energy);
        }

        // 파형 주변 입자
        float nearWave = smoothstep(localThick * 18.0, 0.0, abs(uv.y - y));
        float grain = hash21(gl_FragCoord.xy + vec2(fi * 43.1, t * 31.0));
        field += nearWave * smoothstep(0.72, 1.0, grain) * particleAmount * (0.4 + hi * 1.5);
    }

    // 배경 에너지 필드
    float n1 = fbm(vec2(uv.x * 3.0 + t * 0.08, uv.y * 2.5 - t * 0.06));
    float n2 = fbm(vec2(uv.x * 12.0 - t * 0.12, uv.y * 8.0 + t * 0.08));
    float bg = (n1 * 0.65 + n2 * 0.35);
    bg = smoothstep(0.38, 1.0, bg);
    bg *= energyField * modeField * (0.08 + energy * 0.38);

    // 전체 화면 파티클
    float globalParticles = particles(uv, t, energy, hi, particleAmount);
    globalParticles *= smoothstep(0.12, 0.85, energy);

    // 고주파 글리치 스캔
    float scan = sin(uv.y * RENDERSIZE.y * (0.65 + hi * 0.8) + t * 8.0) * 0.5 + 0.5;
    float scanGlow = scan * hi * electricJitter * 0.035;

    // 수평 방향 전기 노이즈
    float electric = 0.0;
    float row = floor(uv.y * 160.0);
    float rowRand = hash(row + floor(t * 24.0));
    electric = smoothstep(0.94 - hi * 0.2, 1.0, rowRand);
    electric *= hi * electricJitter * 0.18;

    image += glow;
    image += field;
    image += bg;
    image += globalParticles;
    image += scanGlow;
    image += electric;

    // 배경 미세 노이즈
    float grain = hash21(gl_FragCoord.xy + fract(t) * 999.0);
    image += (grain - 0.5) * backgroundNoise * 0.2;

    // 밝기와 콘트라스트
    image = max(image, 0.0);
    image *= brightness * (0.75 + energy * 0.75);
    image = pow(image, 1.0 / max(contrast, 0.001));

    // 비네팅
    float vig = smoothstep(1.15, 0.15, length(p * vec2(1.35, 1.0)));
    image *= mix(1.0, vig, vignette);

    image = clamp(image, 0.0, 1.0);

    vec3 col = colorize(image, uv, energy);

    // 밝은 중심부를 조금 더 날카롭게
    col += vec3(pow(image, 4.0)) * glowAmount * 0.18;

    if (invert)
    {
        col = 1.0 - col;
    }

    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
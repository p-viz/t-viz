/*{
    "DESCRIPTION": "Neon Spatial Line Field - progressive line drawing version",
    "CREDIT": "Original ISF generator adapted for live visual performance",
    "CATEGORIES": ["Generator", "Lines", "3D", "Minimal", "Neon"],
    "INPUTS": [
        {
            "NAME": "Line_Count",
            "TYPE": "float",
            "DEFAULT": 96.0,
            "MIN": 16.0,
            "MAX": 180.0
        },
        {
            "NAME": "Line_Width",
            "TYPE": "float",
            "DEFAULT": 0.010,
            "MIN": 0.001,
            "MAX": 0.06
        },
        {
            "NAME": "Glow",
            "TYPE": "float",
            "DEFAULT": 0.9,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Brightness",
            "TYPE": "float",
            "DEFAULT": 1.2,
            "MIN": 0.0,
            "MAX": 3.0
        },
        {
            "NAME": "Contrast",
            "TYPE": "float",
            "DEFAULT": 1.2,
            "MIN": 0.2,
            "MAX": 3.0
        },
        {
            "NAME": "Motion_Speed",
            "TYPE": "float",
            "DEFAULT": 0.16,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Rotation_Speed",
            "TYPE": "float",
            "DEFAULT": 0.22,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Draw_Speed",
            "TYPE": "float",
            "DEFAULT": 0.22,
            "MIN": 0.01,
            "MAX": 2.0
        },
        {
            "NAME": "Head_Glow",
            "TYPE": "float",
            "DEFAULT": 1.25,
            "MIN": 0.0,
            "MAX": 3.0
        },
        {
            "NAME": "Tail_Fade",
            "TYPE": "float",
            "DEFAULT": 0.2,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "Zoom",
            "TYPE": "float",
            "DEFAULT": 1.12,
            "MIN": 0.2,
            "MAX": 4.0
        },
        {
            "NAME": "Depth",
            "TYPE": "float",
            "DEFAULT": 0.9,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Twist",
            "TYPE": "float",
            "DEFAULT": 0.7,
            "MIN": -3.0,
            "MAX": 3.0
        },
        {
            "NAME": "Turbulence",
            "TYPE": "float",
            "DEFAULT": 0.15,
            "MIN": 0.0,
            "MAX": 1.5
        },
        {
            "NAME": "X_Shift",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -2.0,
            "MAX": 2.0
        },
        {
            "NAME": "Y_Shift",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -2.0,
            "MAX": 2.0
        },
        {
            "NAME": "Scanline",
            "TYPE": "float",
            "DEFAULT": 0.12,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "Vignette",
            "TYPE": "float",
            "DEFAULT": 0.42,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "Color_A",
            "TYPE": "color",
            "DEFAULT": [0.08, 0.45, 1.0, 1.0]
        },
        {
            "NAME": "Color_B",
            "TYPE": "color",
            "DEFAULT": [1.0, 0.10, 0.72, 1.0]
        },
        {
            "NAME": "Color_C",
            "TYPE": "color",
            "DEFAULT": [0.72, 1.0, 0.22, 1.0]
        },
        {
            "NAME": "Background_Color",
            "TYPE": "color",
            "DEFAULT": [0.01, 0.015, 0.05, 1.0]
        },
        {
            "NAME": "Background_Brightness",
            "TYPE": "float",
            "DEFAULT": 0.5,
            "MIN": 0.0,
            "MAX": 2.0
        }
    ]
}*/

#define PI 3.14159265359
#define MAX_LINES 180

mat2 rot2(float a)
{
    float c = cos(a);
    float s = sin(a);
    return mat2(c, -s, s, c);
}

vec3 palette(float t)
{
    t = fract(t);

    vec3 col;
    if (t < 0.33) {
        col = mix(Color_A.rgb, Color_B.rgb, smoothstep(0.0, 0.33, t));
    }
    else if (t < 0.66) {
        col = mix(Color_B.rgb, Color_C.rgb, smoothstep(0.33, 0.66, t));
    }
    else {
        col = mix(Color_C.rgb, Color_A.rgb, smoothstep(0.66, 1.0, t));
    }

    return col;
}

vec3 pathPoint(float t)
{
    float time = TIME * Motion_Speed;

    float a = t * PI * 2.0;
    float b = t * PI * 6.0;

    vec3 p;
    p.x = sin(a + time * 0.85) * 0.85;
    p.y = cos(a * 1.5 - time * 0.65) * 0.65;
    p.z = sin(b + time * 0.45) * Depth;

    float grid = floor(t * 12.0);

    vec3 q;
    q.x = mix(-0.9, 0.9, fract(grid * 0.37));
    q.y = mix(-0.7, 0.7, fract(grid * 0.61));
    q.z = mix(-0.9, 0.9, fract(grid * 0.23));

    p = mix(p, q, 0.38);

    float wobble = Turbulence;
    p.x += sin(t * 37.0 + time * 2.3) * 0.08 * wobble;
    p.y += cos(t * 29.0 - time * 1.7) * 0.08 * wobble;
    p.z += sin(t * 41.0 + time * 1.2) * 0.12 * wobble;

    float twistAmount = Twist * p.z;
    p.xy = rot2(twistAmount) * p.xy;

    return p;
}

vec2 projectPoint(vec3 p)
{
    float cam = 3.2;
    float perspective = cam / (cam + p.z);

    vec2 q = p.xy * perspective;
    q *= Zoom;
    q += vec2(X_Shift, Y_Shift);

    return q;
}

float distToSegment(vec2 p, vec2 a, vec2 b)
{
    vec2 pa = p - a;
    vec2 ba = b - a;
    float h = clamp(dot(pa, ba) / max(dot(ba, ba), 0.0001), 0.0, 1.0);
    return length(pa - ba * h);
}

void main()
{
    vec2 uv = gl_FragCoord.xy / RENDERSIZE.xy;
    vec2 p = uv * 2.0 - 1.0;
    p.x *= RENDERSIZE.x / RENDERSIZE.y;

    float rotTime = TIME * Rotation_Speed;
    p = rot2(rotTime * 0.18) * p;

    vec3 bg = Background_Color.rgb * Background_Brightness;

    float radial = length(p);
    bg += palette(0.55 + radial * 0.2 + TIME * 0.02) * exp(-radial * 2.5) * 0.10;

    vec3 finalColor = bg;
    vec3 lineColor = vec3(0.0);

    float count = clamp(Line_Count, 8.0, float(MAX_LINES));

    // 0.0~1.0 사이클 진행도
    float drawProgress = fract(TIME * Draw_Speed);
    float headPos = drawProgress * (count - 1.0);

    for (int i = 0; i < MAX_LINES; i++)
    {
        float fi = float(i);

        if (fi >= count - 1.0) {
            break;
        }

        // 아직 그려지지 않은 구간은 스킵
        if (fi > headPos) {
            break;
        }

        float t1 = fi / count;
        float t2 = (fi + 1.0) / count;

        vec3 a3 = pathPoint(t1);
        vec3 b3 = pathPoint(t2);

        float rotA = rotTime + sin(TIME * 0.11) * 0.25;

        a3.xz = rot2(rotA * 0.7) * a3.xz;
        b3.xz = rot2(rotA * 0.7) * b3.xz;

        a3.yz = rot2(rotA * 0.45) * a3.yz;
        b3.yz = rot2(rotA * 0.45) * b3.yz;

        vec2 a = projectPoint(a3);
        vec2 b = projectPoint(b3);

        float d = distToSegment(p, a, b);

        float depthFade = 0.55 + 0.45 * smoothstep(-1.2, 1.2, (a3.z + b3.z) * 0.5);
        float pulse = 0.82 + 0.18 * sin(TIME * 2.0 + fi * 0.17);

        vec3 c = palette(t1 + TIME * 0.03 + a3.z * 0.15);
        c *= depthFade * pulse;

        // 그려지는 앞부분(헤드)에 가까울수록 더 밝게
        float headDist = abs(fi - headPos);
        float headBoost = exp(-headDist * 2.8) * Head_Glow;

        // 꼬리 페이드
        float trail = 1.0;
        if (Tail_Fade > 0.001) {
            trail = mix(1.0, smoothstep(0.0, 1.0, fi / max(headPos + 0.0001, 0.0001)), Tail_Fade);
        }

        float core = 1.0 - smoothstep(0.0, Line_Width, d);
        float halo = exp(-d * 36.0) * Glow;
        float wideHalo = exp(-d * 10.0) * Glow * 0.22;

        float intensity = trail + headBoost * 0.9;

        lineColor += c * (core * 1.4 + halo * 0.8 + wideHalo * 0.35) * intensity;

        // 헤드 부분은 더 강조
        if (headDist < 1.2) {
            float headMask = exp(-headDist * 4.0);
            lineColor += c * exp(-d * 18.0) * Head_Glow * 0.9 * headMask;
        }
    }

    finalColor += lineColor;

    float centerLight = exp(-length(p) * 3.2) * 0.18 * Glow;
    finalColor += palette(TIME * 0.025) * centerLight;

    float scan = 0.5 + 0.5 * sin((uv.y * RENDERSIZE.y) * 0.8);
    finalColor *= mix(1.0, 0.82 + scan * 0.18, Scanline);

    float vig = smoothstep(1.55, 0.15, length(p));
    finalColor *= mix(1.0, vig, Vignette);

    finalColor *= Brightness;
    finalColor = pow(max(finalColor, vec3(0.0)), vec3(1.0 / max(Contrast, 0.001)));

    gl_FragColor = vec4(finalColor, 1.0);
}
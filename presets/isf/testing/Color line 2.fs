/*{
    "ISFVSN":"2",
    "TYPE":"IMAGE",
    "INPUTS":[
        {
            "NAME":"Rate",
            "TYPE":"float",
            "DEFAULT":0.35,
            "MIN":0.0,
            "MAX":2.0
        },
        {
            "NAME":"Move",
            "TYPE":"float",
            "DEFAULT":0.5,
            "MIN":0.0,
            "MAX":2.0
        },
        {
            "NAME":"Lines",
            "TYPE":"float",
            "DEFAULT":12.0,
            "MIN":1.0,
            "MAX":60.0
        },
        {
            "NAME":"LineWidth",
            "TYPE":"float",
            "DEFAULT":0.018,
            "MIN":0.002,
            "MAX":0.08
        },
        {
            "NAME":"LineLength",
            "TYPE":"float",
            "DEFAULT":0.35,
            "MIN":0.05,
            "MAX":1.50
        },
        {
            "NAME":"Spread",
            "TYPE":"float",
            "DEFAULT":0.55,
            "MIN":0.05,
            "MAX":1.50
        },
        {
            "NAME":"RotateAmount",
            "TYPE":"float",
            "DEFAULT":1.0,
            "MIN":0.0,
            "MAX":3.0
        },
        {
            "NAME":"Drift",
            "TYPE":"float",
            "DEFAULT":0.25,
            "MIN":0.0,
            "MAX":1.0
        },
        {
            "NAME":"Pulse",
            "TYPE":"float",
            "DEFAULT":0.35,
            "MIN":0.0,
            "MAX":2.0
        },
        {
            "NAME":"Glow",
            "TYPE":"float",
            "DEFAULT":1.2,
            "MIN":0.0,
            "MAX":4.0
        },
        {
            "NAME":"Brightness",
            "TYPE":"float",
            "DEFAULT":1.0,
            "MIN":0.0,
            "MAX":3.0
        },
        {
            "NAME":"ColorShift",
            "TYPE":"float",
            "DEFAULT":0.35,
            "MIN":0.0,
            "MAX":3.0
        },
        {
            "NAME":"Red1",
            "TYPE":"float",
            "DEFAULT":0.36,
            "MIN":0.0,
            "MAX":1.0
        },
        {
            "NAME":"Green1",
            "TYPE":"float",
            "DEFAULT":0.32,
            "MIN":0.0,
            "MAX":1.0
        },
        {
            "NAME":"Blue1",
            "TYPE":"float",
            "DEFAULT":0.45,
            "MIN":0.0,
            "MAX":1.0
        },
        {
            "NAME":"Red2",
            "TYPE":"float",
            "DEFAULT":0.10,
            "MIN":0.0,
            "MAX":1.0
        },
        {
            "NAME":"Green2",
            "TYPE":"float",
            "DEFAULT":0.65,
            "MIN":0.0,
            "MAX":1.0
        },
        {
            "NAME":"Blue2",
            "TYPE":"float",
            "DEFAULT":1.00,
            "MIN":0.0,
            "MAX":1.0
        },
        {
            "NAME":"Background",
            "TYPE":"float",
            "DEFAULT":0.0,
            "MIN":0.0,
            "MAX":1.0
        },
        {
            "NAME":"Vignette",
            "TYPE":"float",
            "DEFAULT":0.25,
            "MIN":0.0,
            "MAX":1.0
        }
    ]
}*/

const float TAU = 6.28318530718;

vec2 rotate2D(vec2 v, float a)
{
    float c = cos(a);
    float s = sin(a);
    return vec2(v.x * c - v.y * s, v.x * s + v.y * c);
}

float hash(float n)
{
    return fract(sin(n) * 43758.5453123);
}

vec2 hash2(float n)
{
    return vec2(
        hash(n * 1.137 + 1.0),
        hash(n * 1.731 + 2.0)
    );
}

float lineDist(vec2 a, vec2 b, vec2 p)
{
    vec2 pa = p - a;
    vec2 ba = b - a;

    float denom = max(dot(ba, ba), 0.0001);
    float t = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    vec2 c = a + ba * t;

    return length(p - c);
}

void main()
{
    vec2 uv = gl_FragCoord.xy / RENDERSIZE.xy;
    uv -= 0.5;
    uv.x *= RENDERSIZE.x / RENDERSIZE.y;

    float t = TIME * (0.15 + Rate * 1.85);
    float baseMove = Move * TAU;
    float L = floor(Lines);

    vec3 colorA = vec3(Red1, Green1, Blue1);
    vec3 colorB = vec3(Red2, Green2, Blue2);

    vec3 colAccum = vec3(0.0);
    float energyAccum = 0.0;

    for (float i = 0.0; i < 60.0; i++)
    {
        if (i >= L) break;

        float id = i + 1.0;
        float seed = id * 10.173;

        vec2 center = (hash2(seed) - 0.5) * Spread * 1.4;

        vec2 driftVec = vec2(
            sin(t * (0.55 + hash(seed + 4.0)) + seed),
            cos(t * (0.70 + hash(seed + 5.0)) + seed * 1.31)
        ) * Drift * 0.18;

        center += driftVec;

        float signDir = mix(-1.0, 1.0, step(0.5, hash(seed + 6.0)));
        float ang = hash(seed + 2.0) * TAU
                  + baseMove
                  + t * RotateAmount * signDir * (0.35 + hash(seed + 3.0) * 1.25);

        float localLen = LineLength * (0.45 + hash(seed + 7.0) * 1.1);
        vec2 dir = vec2(cos(ang), sin(ang));

        vec2 a = center - dir * localLen * 0.5;
        vec2 b = center + dir * localLen * 0.5;

        float d = lineDist(a, b, uv);

        float pulse = 1.0 + Pulse * 0.5 * sin(t * (1.0 + hash(seed + 8.0) * 2.0) + seed * 0.7);

        float lineVal = (LineWidth * pulse) / (d + 0.003);

        float mixAmt = 0.5 + 0.5 * sin(seed * 0.21 + t * ColorShift);
        vec3 lineColor = mix(colorA, colorB, mixAmt);

        colAccum += lineColor * lineVal;
        energyAccum += lineVal;
    }

    colAccum *= Glow / max(L * 0.35, 1.0);

    // 과도한 밝기 방지 + 더 부드러운 발광
    vec3 col = 1.0 - exp(-colAccum * Brightness * 0.28);

    // 배경 밝기
    col += vec3(Background);

    // 비네트
    float r = length(uv);
    float vig = 1.0 - Vignette * smoothstep(0.15, 0.85, r);
    col *= vig;

    col = clamp(col, 0.0, 1.0);

    gl_FragColor = vec4(col, 1.0);
}
/*{
    "DESCRIPTION": "Noise line field shader optimized for MadMapper with color, scale, coordinate and motion controls.",
    "CREDIT": "Based on glslsandbox shader / modified for ISF and MadMapper",
    "ISFVSN": "2",
    "CATEGORIES": [
        "Generator",
        "Noise",
        "Lines",
        "Abstract"
    ],
    "INPUTS": [
        {
            "NAME": "speed",
            "TYPE": "float",
            "DEFAULT": 0.35,
            "MIN": 0.0,
            "MAX": 3.0,
            "LABEL": "Speed"
        },
        {
            "NAME": "lineCount",
            "TYPE": "float",
            "DEFAULT": 36.0,
            "MIN": 5.0,
            "MAX": 80.0,
            "LABEL": "Line Count"
        },
        {
            "NAME": "lineThickness",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.1,
            "MAX": 5.0,
            "LABEL": "Line Thickness"
        },
        {
            "NAME": "scale",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.2,
            "MAX": 5.0,
            "LABEL": "Scale"
        },
        {
            "NAME": "noiseScale",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.1,
            "MAX": 8.0,
            "LABEL": "Noise Scale"
        },
        {
            "NAME": "noiseAmount",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.0,
            "MAX": 4.0,
            "LABEL": "Noise Amount"
        },
        {
            "NAME": "moveX",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -3.0,
            "MAX": 3.0,
            "LABEL": "Move X"
        },
        {
            "NAME": "moveY",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -3.0,
            "MAX": 3.0,
            "LABEL": "Move Y"
        },
        {
            "NAME": "center",
            "TYPE": "point2D",
            "DEFAULT": [0.0, 0.0],
            "LABEL": "Center"
        },
        {
            "NAME": "rotation",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -3.14159,
            "MAX": 3.14159,
            "LABEL": "Rotation"
        },
        {
            "NAME": "brightness",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.0,
            "MAX": 5.0,
            "LABEL": "Brightness"
        },
        {
            "NAME": "contrast",
            "TYPE": "float",
            "DEFAULT": 1.2,
            "MIN": 0.2,
            "MAX": 4.0,
            "LABEL": "Contrast"
        },
        {
            "NAME": "colorA",
            "TYPE": "color",
            "DEFAULT": [0.1, 0.4, 1.0, 1.0],
            "LABEL": "Color A"
        },
        {
            "NAME": "colorB",
            "TYPE": "color",
            "DEFAULT": [1.0, 0.35, 0.1, 1.0],
            "LABEL": "Color B"
        },
        {
            "NAME": "colorMix",
            "TYPE": "float",
            "DEFAULT": 0.25,
            "MIN": 0.0,
            "MAX": 1.0,
            "LABEL": "Color Mix"
        },
        {
            "NAME": "vignette",
            "TYPE": "float",
            "DEFAULT": 0.35,
            "MIN": 0.0,
            "MAX": 2.0,
            "LABEL": "Vignette"
        }
    ]
}*/

float Hash(vec2 p, float s)
{
    vec3 p2 = vec3(p.xy, 27.0 * abs(sin(s)));
    return fract(sin(dot(p2, vec3(27.1, 61.7, 12.4))) * 273758.5453123);
}

float noise(vec2 p, float s)
{
    vec2 i = floor(p);
    vec2 f = fract(p);

    f *= f * (3.0 - 2.0 * f);

    float a = Hash(i + vec2(0.0, 0.0), s);
    float b = Hash(i + vec2(1.0, 0.0), s);
    float c = Hash(i + vec2(0.0, 1.0), s);
    float d = Hash(i + vec2(1.0, 1.0), s);

    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y) * s;
}

float fbm(vec2 p)
{
    p *= noiseScale;

    float v = 0.0;

    v -= noise(p * 2.0, 0.25);
    v += noise(p * 1.1, 0.50) - noise(p * 1.1, 0.25);
    v += noise(p * 2.1, 0.25) - noise(p * 2.1, 0.125);
    v += noise(p * 4.1, 0.125) - noise(p * 8.1, 0.0625);
    v += noise(p * 8.1, 0.0625) - noise(p * 16.0, 0.03125);
    v += noise(p * 16.1, 0.03125);

    return v * noiseAmount;
}

mat2 rot(float a)
{
    float s = sin(a);
    float c = cos(a);
    return mat2(c, -s, s, c);
}

vec3 applyContrast(vec3 col, float amount)
{
    return (col - 0.5) * amount + 0.5;
}

void main(void)
{
    float worktime = TIME * speed;

    vec2 uv = gl_FragCoord.xy / RENDERSIZE.xy;
    uv = uv * 2.0 - 1.0;

    uv.x *= RENDERSIZE.x / RENDERSIZE.y;

    uv -= center;
    uv += vec2(moveX, moveY);

    uv *= scale;
    uv *= rot(rotation);

    vec3 finalColor = vec3(0.0);

    for (int j = 0; j < 80; j++)
    {
        float i = float(j);

        if (i >= lineCount) {
            break;
        }

        float fi = i + 9.8;

        float n = fbm(uv + worktime / max(fi, 0.001));

        float denom = abs((uv.x + n) * (fi * 100.0));
        denom = max(denom, 0.0001);

        float t = lineThickness * 5.0 / denom;

        vec3 lineColor = mix(colorA.rgb, colorB.rgb, colorMix + 0.5 * sin(fi * 0.08 + worktime * 0.2));
        finalColor += t * lineColor;
    }

    finalColor *= brightness;

    finalColor = applyContrast(finalColor, contrast);

    float vig = 1.0 - length(uv) * vignette;
    finalColor *= max(vig, 0.0);

    finalColor = max(finalColor, vec3(0.0));

    gl_FragColor = vec4(finalColor, 1.0);
}
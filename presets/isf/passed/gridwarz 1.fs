/*{
  "DESCRIPTION": "Endless retro-futuristic wireframe grid with horizon sphere and procedural mountains",
  "CREDIT": "OpenAI",
  "ISFVSN": "2",
  "CATEGORIES": [
    "Generator",
    "3D",
    "Wireframe",
    "Synthwave"
  ],
  "INPUTS": [
    {
      "NAME": "speed",
      "TYPE": "float",
      "DEFAULT": 1.0,
      "MIN": -5.0,
      "MAX": 5.0
    },
    {
      "NAME": "gridRoughness",
      "TYPE": "float",
      "DEFAULT": 0.35,
      "MIN": 0.0,
      "MAX": 2.0
    },
    {
      "NAME": "gridResolution",
      "TYPE": "float",
      "DEFAULT": 18.0,
      "MIN": 4.0,
      "MAX": 64.0
    },
    {
      "NAME": "palette",
      "TYPE": "float",
      "DEFAULT": 0.0,
      "MIN": 0.0,
      "MAX": 4.0
    },
    {
      "NAME": "sunSize",
      "TYPE": "float",
      "DEFAULT": 0.22,
      "MIN": 0.05,
      "MAX": 0.6
    },
    {
      "NAME": "mountainSize",
      "TYPE": "float",
      "DEFAULT": 0.45,
      "MIN": 0.0,
      "MAX": 2.0
    },
    {
      "NAME": "lineThickness",
      "TYPE": "float",
      "DEFAULT": 0.035,
      "MIN": 0.002,
      "MAX": 0.12
    },
    {
      "NAME": "glow",
      "TYPE": "float",
      "DEFAULT": 1.2,
      "MIN": 0.0,
      "MAX": 4.0
    }
  ]
}*/

#ifdef GL_ES
precision mediump float;
#endif

#define PI 3.14159265359

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1,311.7))) * 43758.5453123);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);

    float a = hash(i);
    float b = hash(i + vec2(1.0,0.0));
    float c = hash(i + vec2(0.0,1.0));
    float d = hash(i + vec2(1.0,1.0));

    vec2 u = f * f * (3.0 - 2.0 * f);

    return mix(a,b,u.x)
         + (c-a)*u.y*(1.0-u.x)
         + (d-b)*u.x*u.y;
}

vec3 paletteColor(float t, float mode) {

    vec3 a;
    vec3 b;

    if (mode < 1.0) {
        // synthwave
        a = vec3(0.1, 0.0, 0.2);
        b = vec3(1.0, 0.2, 0.8);
    }
    else if (mode < 2.0) {
        // cyan sunset
        a = vec3(0.0, 0.1, 0.2);
        b = vec3(0.2, 1.0, 0.9);
    }
    else if (mode < 3.0) {
        // fire
        a = vec3(0.2, 0.0, 0.0);
        b = vec3(1.0, 0.7, 0.1);
    }
    else {
        // toxic neon
        a = vec3(0.0, 0.15, 0.0);
        b = vec3(0.7, 1.0, 0.2);
    }

    return mix(a, b, t);
}

void main() {

    vec2 uv = isf_FragNormCoord.xy;
    vec2 p = uv * 2.0 - 1.0;

    p.x *= RENDERSIZE.x / RENDERSIZE.y;

    vec3 col = vec3(0.0);

    // SKY GRADIENT
    float skyGrad = smoothstep(-1.0, 0.4, p.y);
    col += paletteColor(skyGrad * 0.6, palette) * 0.25;

    // HORIZON SUN/SPHERE
    vec2 sunPos = vec2(0.0, -0.08);

    float sun = length(p - sunPos);
    float sunMask = smoothstep(sunSize, sunSize * 0.55, sun);

    vec3 sunCol = paletteColor(1.0, palette);

    // striped synthwave sun
    float stripes = step(
        0.5,
        fract((p.y + TIME * 0.02) * 40.0)
    );

    sunMask *= mix(0.45, 1.0, stripes);

    col += sunCol * sunMask * 1.5;

    // MOUNTAINS
    float mountainLine = -0.05;

    float mountainNoise =
        noise(vec2(p.x * 2.0, 0.0)) * 0.35 +
        noise(vec2(p.x * 5.0, 1.0)) * 0.18;

    mountainLine += mountainNoise * mountainSize;

    float mountainMask = smoothstep(
        mountainLine + 0.015,
        mountainLine,
        p.y
    );

    vec3 mountainCol = paletteColor(0.7, palette);

    col += mountainCol * mountainMask * 0.5;

    // GRID FLOOR
    if (p.y < 0.0) {

        // pseudo perspective
        float depth = 1.0 / max(0.02, -p.y + 0.02);

        vec2 gridUV;

        gridUV.x = p.x * depth;
        gridUV.y = depth + TIME * speed;

        // rough terrain displacement
        float terrain =
            noise(gridUV * 0.4) * gridRoughness +
            sin(gridUV.x * 2.0) * 0.15 * gridRoughness;

        gridUV.y += terrain;

        float res = gridResolution;

        vec2 cell = abs(fract(gridUV * res) - 0.5);

        float line = min(cell.x, cell.y);

        float thickness =
            lineThickness / max(depth * 0.18, 0.12);

        float gridMask = smoothstep(
            thickness,
            thickness * 0.2,
            line
        );

        // depth fade
        gridMask *= smoothstep(0.0, 0.12, -p.y);

        // perspective brightness
        float fade = 1.0 / (1.0 + depth * 0.08);

        vec3 gridCol =
            paletteColor(
                fract(depth * 0.04),
                palette
            );

        col += gridCol * gridMask * fade * glow;

        // bloom
        col += gridCol * pow(gridMask, 5.0) * 0.35 * glow;
    }

    // horizon glow
    float horizonGlow = exp(-abs(p.y + 0.02) * 12.0);

    col += paletteColor(1.0, palette) * horizonGlow * 0.25;

    // vignette
    float vignette = 1.0 - dot(p * 0.35, p * 0.35);

    col *= vignette;

    gl_FragColor = vec4(col, 1.0);
}
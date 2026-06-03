/*{
  "DESCRIPTION": "Cyberwave synthwave landscape",
  "CREDIT": "ISF",
  "ISFVSN": "2",
  "CATEGORIES": ["Retro", "Synthwave"],
  "INPUTS": [
    { "NAME": "sunSize",         "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.05, "MAX": 0.55 },
    { "NAME": "sunPosition",     "TYPE": "float", "DEFAULT": 0.5,  "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "sunHue",          "TYPE": "float", "DEFAULT": 0.04, "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "sunGradient",     "TYPE": "float", "DEFAULT": 0.6,  "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "lineHue",         "TYPE": "float", "DEFAULT": 0.5,  "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "skyHue",          "TYPE": "float", "DEFAULT": 0.75, "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "starAmount",      "TYPE": "float", "DEFAULT": 0.5,  "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "gridSpeed",       "TYPE": "float", "DEFAULT": 0.4,  "MIN": 0.0,  "MAX": 2.0 },
    { "NAME": "gridResolution",  "TYPE": "float", "DEFAULT": 6.0,  "MIN": 1.0,  "MAX": 24.0 },
    { "NAME": "gridWarp",        "TYPE": "float", "DEFAULT": 0.3,  "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "mountainHeight",  "TYPE": "float", "DEFAULT": 0.32, "MIN": 0.02, "MAX": 0.65 },
    { "NAME": "mountainShape",   "TYPE": "float", "DEFAULT": 0.58,  "MIN": 0.0,  "MAX": 1.0 },
    { "NAME": "horizonPosition", "TYPE": "float", "DEFAULT": 0.31, "MIN": 0.0,  "MAX": 1.0 }
  ]
}*/

precision highp float;

// ── Color ────────────────────────────────────────────────────

vec3 hue2rgb(float h) {
    h = fract(h);
    float r = abs(h * 6.0 - 3.0) - 1.0;
    float g = 2.0 - abs(h * 6.0 - 2.0);
    float b = 2.0 - abs(h * 6.0 - 4.0);
    return clamp(vec3(r, g, b), 0.0, 1.0);
}

// ── Hash / Noise ─────────────────────────────────────────────

float hash(float n)  { return fract(sin(n) * 43758.5453123); }
float hash2(vec2 p)  { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float hash2b(vec2 p) { return fract(sin(dot(p, vec2(269.5, 183.3))) * 17231.5); }

float vnoise(float x) {
    float i = floor(x); float f = fract(x);
    return mix(hash(i), hash(i + 1.0), smoothstep(0.0, 1.0, f));
}

// ── Mountain profile ─────────────────────────────────────────

float mountainProfile(float x, float side, float shape) {
    float base       = (side < 0.5) ? x : (1.0 - x);
    float s          = shape;
    float sideOffset = (side < 0.5) ? 0.0 : 7.391;

    float f0 = 1.5  + s * 5.0;
    float f1 = 4.0  + s * 9.0;
    float f2 = 9.0  + sin(s * 6.28318) * 6.0;
    float f3 = 18.0 + cos(s * 9.42478) * 8.0;
    float f4 = 33.0 + s * 12.0;

    float ph0 = s * 6.28318  + sideOffset * 1.3;
    float ph1 = s * 11.1     + sideOffset * 2.7;
    float ph2 = s * 17.3     + sideOffset * 0.9;
    float ph3 = s * 23.7     + sideOffset * 3.1;
    float ph4 = s * 41.2     + sideOffset * 1.7;

    float a0 = 0.5  + 0.5  * sin(s * 3.14159);
    float a1 = 0.5  + 0.5  * cos(s * 6.28318);
    float a2 = 0.25 + 0.25 * sin(s * 9.42478 + 1.0);
    float a3 = 0.12 + 0.12 * cos(s * 13.0);
    float a4 = 0.08;

    float h = 0.0;
    h += vnoise(base * f0 + ph0) * a0;
    h += vnoise(base * f1 + ph1) * a1;
    h += vnoise(base * f2 + ph2) * a2;
    h += vnoise(base * f3 + ph3) * a3;
    h += vnoise(base * f4 + ph4) * a4;
    h /= (a0 + a1 + a2 + a3 + a4);

    float spread = 0.3 + 0.4 * sin(s * 4.71239 + 0.5 + sideOffset);
    float fade   = (side < 0.5)
        ? smoothstep(0.0, spread, 1.0 - x)
        : smoothstep(0.0, spread, x);

    return h * fade * mountainHeight;
}

float mountainSilhouette(vec2 uv, float horizon) {
    float mL = mountainProfile(uv.x, 0.0, mountainShape);
    float mR = mountainProfile(uv.x, 1.0, mountainShape);
    return step(uv.y, horizon + max(mL, mR));
}

float mountainEdge(vec2 uv, float horizon) {
    float mL      = mountainProfile(uv.x, 0.0, mountainShape);
    float mR      = mountainProfile(uv.x, 1.0, mountainShape);
    float surfaceY = horizon + max(mL, mR);
    return smoothstep(0.004, 0.0, abs(uv.y - surfaceY));
}

// ── Stars ────────────────────────────────────────────────────

float drawStars(vec2 uv, float horizon) {
    if (uv.y < horizon) return 0.0;
    if (starAmount <= 0.0) return 0.0;

    float density = mix(30.0, 120.0, starAmount);
    vec2  cell    = floor(uv * density);
    vec2  local   = fract(uv * density);

    float h1 = hash2(cell);
    float h2 = hash2b(cell);
    float h3 = hash2(cell + 0.5);

    if (h1 > starAmount * 0.85 + 0.05) return 0.0;

    vec2  starPos = vec2(h2, h3);
    float dist    = length(local - starPos);
    float size    = 0.04 + h1 * 0.06;
    float twinkle = 0.7 + 0.3 * sin(TIME * (2.0 + h1 * 4.0) + h2 * 6.28);
    float star    = smoothstep(size, size * 0.2, dist) * twinkle;

    star *= smoothstep(horizon, horizon + 0.08, uv.y);
    return star;
}

// ── Sky ──────────────────────────────────────────────────────

vec3 drawSky(vec2 uv, float horizon) {
    float t     = smoothstep(horizon, 1.0, uv.y);
    vec3 skyTop = hue2rgb(skyHue) * 0.15;
    vec3 skyBot = hue2rgb(fract(skyHue + 0.08)) * 0.4;
    return mix(skyBot, skyTop, t);
}

// ── Sun ──────────────────────────────────────────────────────

float sunYPosition(float horizon) {
    return horizon + mix(-sunSize * 1.5, sunSize * 2.5, sunPosition);
}

vec4 drawSun(vec2 uv, float horizon) {
    float aspect    = RENDERSIZE.x / RENDERSIZE.y;
    float sunY      = sunYPosition(horizon);
    vec2  sunCenter = vec2(0.5, sunY);
    vec2  delta     = (uv - sunCenter) * vec2(aspect, 1.0);
    float dist      = length(delta);
    float radius    = sunSize;

    if (dist > radius * 1.5) return vec4(0.0);

    float gradT  = clamp((uv.y - (sunCenter.y - radius)) / (radius * 2.0), 0.0, 1.0);
    vec3 topCol  = hue2rgb(fract(sunHue + 0.08));
    vec3 botCol  = hue2rgb(fract(sunHue - 0.05));
    vec3 gradCol = mix(botCol, topCol, mix(0.5, gradT, sunGradient));

    float stripe = step(0.5, fract((uv.y - sunCenter.y) / (radius * 2.0) * 20.0));
    float mask   = smoothstep(radius, radius * 0.92, dist);
    vec3  col    = gradCol * mask * (0.65 + 0.35 * stripe);
    float halo   = smoothstep(radius * 1.5, radius * 0.95, dist) * 0.3;
    col += gradCol * halo;

    return vec4(col, mask);
}

// ── Grid ─────────────────────────────────────────────────────

vec3 drawGrid(vec2 uv, float horizon, float t, vec3 lineCol, vec3 sunCol) {
    if (uv.y > horizon) return vec3(0.0);

    float depth  = horizon - uv.y;
    float perspY = 1.0 / max(depth / horizon, 0.001);
    float scroll = fract(t * gridSpeed);

    float warpX    = sin(uv.y * 18.0 + t * 1.5) * gridWarp * 0.012;
    float warpY    = sin(uv.x * 14.0 + t * 1.2) * gridWarp * 0.008;
    vec2  warpedUV = vec2(uv.x + warpX, uv.y + warpY);
    float wDepth   = horizon - warpedUV.y;
    float wPerspY  = 1.0 / max(wDepth / horizon, 0.001);

    float res    = gridResolution;
    float cx     = warpedUV.x - 0.5;
    float vline  = cx * wPerspY * 0.5;
    float vgrid  = abs(fract(vline * res + 0.5) - 0.5);
    float vthick = 0.5 / (wPerspY * res + 1.0);
    float vl     = smoothstep(vthick, 0.0, vgrid * wDepth / horizon);

    float hline = wPerspY + scroll * res;
    float hgrid = abs(fract(hline * (res / 12.0) + 0.5) - 0.5);
    float hl    = smoothstep(0.003, 0.0, hgrid * wDepth);

    float grid     = max(vl, hl);
    float fade     = smoothstep(0.0, 0.06, depth);
    float edgeFade = smoothstep(0.0, 0.12, min(uv.x, 1.0 - uv.x));

    float centerDist  = abs(uv.x - 0.5);
    float sunHigh     = smoothstep(0.2, 0.7, sunPosition);
    float reflectStr  = clamp((1.0 - mountainHeight * 1.5) * sunHigh, 0.0, 1.0);
    float reflectX    = smoothstep(0.3, 0.0, centerDist);
    float reflectY    = smoothstep(0.0, 0.15, depth) * smoothstep(0.5, 0.1, depth);
    float reflectBand = reflectX * reflectY * reflectStr * 0.6;
    vec3  reflectCol  = sunCol * reflectBand;

    return (lineCol * grid * fade * edgeFade) + reflectCol;
}

// ── Main ─────────────────────────────────────────────────────

void main() {
    vec2  uv      = isf_FragNormCoord;
    float t       = TIME;
    float horizon = horizonPosition;

    vec3 sunCol  = hue2rgb(sunHue);
    vec3 lineCol = hue2rgb(lineHue);

    vec3 col = vec3(0.0);

    // Layer 1: Sky
    if (uv.y >= horizon) {
        col = drawSky(uv, horizon);
    } else {
        col = hue2rgb(skyHue) * 0.08 * smoothstep(0.0, horizon, uv.y);
    }

    // Layer 2: Stars
    float stars = drawStars(uv, horizon);
    col += vec3(stars);

    // Layer 3: Sun glow and disk — sky only
    if (uv.y >= horizon) {
        float aspect = RENDERSIZE.x / RENDERSIZE.y;
        float sunY   = sunYPosition(horizon);
        vec2  delta  = (uv - vec2(0.5, sunY)) * vec2(aspect, 1.0);
        float sd     = length(delta);
        float glow   = pow(1.0 - smoothstep(sunSize, sunSize * 2.2, sd), 2.0) * 0.35;
        col += sunCol * glow;

        vec4 sun = drawSun(uv, horizon);
        col = mix(col, sun.rgb, sun.a);
    }

    // Layer 4: Grid floor
    if (uv.y < horizon) {
        col += drawGrid(uv, horizon, t, lineCol, sunCol);
    }

    // Layer 5: Mountain silhouette
    if (uv.y > horizon) {
        float mFill = mountainSilhouette(uv, horizon);
        if (mFill > 0.0) {
            vec3 mountainBase = hue2rgb(skyHue) * 0.1;
            col = mix(col, mountainBase, mFill);
        }
    }

    // Layer 6: Mountain edge outline
    float mEdge = mountainEdge(uv, horizon);
    col += lineCol * mEdge;

    // Vignette
    float vig = 1.0 - smoothstep(0.35, 1.1, length((uv - 0.5) * vec2(1.1, 1.0)));
    col *= 0.55 + 0.45 * vig;

    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
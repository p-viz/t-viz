/*{
  "DESCRIPTION": "Infinite SF Space Tunnel (Extended Controls)",
  "CATEGORIES": [ "Generator" ],
  "INPUTS": [
    { "NAME": "speed", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.0, "MAX": 2.0 },
    { "NAME": "zoom", "TYPE": "float", "DEFAULT": 1.5, "MIN": 0.5, "MAX": 5.0 },
    { "NAME": "scale", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.2, "MAX": 3.0 },

    { "NAME": "colorShift", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.0, "MAX": 1.0 },

    { "NAME": "tunnelFreq", "TYPE": "float", "DEFAULT": 10.0, "MIN": 2.0, "MAX": 30.0 },
    { "NAME": "rotationSpeed", "TYPE": "float", "DEFAULT": 0.5, "MIN": -3.0, "MAX": 3.0 },

    { "NAME": "starDensity", "TYPE": "float", "DEFAULT": 0.98, "MIN": 0.9, "MAX": 0.999 },
    { "NAME": "starBrightness", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 3.0 },

    { "NAME": "brightness", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 3.0 },
    { "NAME": "contrast", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.5, "MAX": 2.0 },

    { "NAME": "colorA", "TYPE": "color", "DEFAULT": [1.0, 0.2, 0.8, 1.0] },
    { "NAME": "colorB", "TYPE": "color", "DEFAULT": [0.2, 0.6, 1.0, 1.0] },
    { "NAME": "colorC", "TYPE": "color", "DEFAULT": [0.9, 0.3, 0.2, 1.0] }
  ]
}*/

void main() {
    vec2 uv = (gl_FragCoord.xy / RENDERSIZE.xy) - 0.5;
    uv.x *= RENDERSIZE.x / RENDERSIZE.y;

    // 🔹 스케일 적용
    uv *= scale;

    float t = TIME * speed;

    float r = length(uv) * zoom;
    float a = atan(uv.y, uv.x);

    // 🔹 터널 밀도 조절
    float tunnel = sin(tunnelFreq * log(r) - t * 4.0);

    // 🔹 회전 속도
    a += t * rotationSpeed;

    // 🔹 별 생성
    float stars = fract(sin(dot(uv * 100.0, vec2(12.9898,78.233))) * 43758.5453);
    stars = step(starDensity, stars) * starBrightness;

    // 🔹 색상 믹스 (커스터마이즈 가능)
    float wave = sin(a + colorShift * 6.2831);

    vec3 col = mix(colorA.rgb, colorB.rgb, wave * 0.5 + 0.5);
    col = mix(col, colorC.rgb, sin(a + t) * 0.5 + 0.5);

    col *= tunnel;
    col += stars;

    // 🔹 깊이감
    col *= 1.0 / (r + 0.2);

    // 🔹 후처리 (밝기 & 대비)
    col = (col - 0.5) * contrast + 0.5;
    col *= brightness;

    gl_FragColor = vec4(col, 1.0);
}
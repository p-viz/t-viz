/*{
    "DESCRIPTION": "소리 파형 시각화 멀티스타일 v2",
    "CREDIT": "Custom ISF for MadMapper",
    "ISFVSN": "2",
    "CATEGORIES": ["Audio Visualizer", "Generator"],
    "INPUTS": [
        {
            "NAME": "inputAudio",
            "TYPE": "image",
            "LABEL": "Audio Waveform Texture"
        },
        {
            "NAME": "waveStyle",
            "LABEL": "파형스타일 0=Osc 1=Bars 2=Dots 3=Fill 4=Radial",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": 0.0,
            "MAX": 4.0
        },
        {
            "NAME": "offsetX",
            "LABEL": "수평이동 X (-1 ~ 1)",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -1.0,
            "MAX": 1.0
        },
        {
            "NAME": "offsetY",
            "LABEL": "수직이동 Y (-1 ~ 1)",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -1.0,
            "MAX": 1.0
        },
        {
            "NAME": "amplitude",
            "LABEL": "진폭 Amplitude",
            "TYPE": "float",
            "DEFAULT": 0.75,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "lineWidth",
            "LABEL": "선두께 Line Width",
            "TYPE": "float",
            "DEFAULT": 0.004,
            "MIN": 0.001,
            "MAX": 0.02
        },
        {
            "NAME": "glowRadius",
            "LABEL": "발광반경 Glow Radius",
            "TYPE": "float",
            "DEFAULT": 2.0,
            "MIN": 0.5,
            "MAX": 8.0
        },
        {
            "NAME": "glowStrength",
            "LABEL": "발광강도 Glow Strength",
            "TYPE": "float",
            "DEFAULT": 0.85,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "mirrorIntensity",
            "LABEL": "반사강도 Mirror",
            "TYPE": "float",
            "DEFAULT": 0.45,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "waveColor",
            "LABEL": "파형색상 Color",
            "TYPE": "color",
            "DEFAULT": [0.82, 0.91, 1.0, 1.0]
        },
        {
            "NAME": "centerLineVis",
            "LABEL": "중앙선 Center Line",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.0,
            "MAX": 1.0
        }
    ]
}*/

#define PI 3.14159265358979

void main() {

    // ── 좌표 설정 ──────────────────────────────────
    vec2 uv  = isf_FragNormCoord;           // 0~1
    vec2 st  = uv * 2.0 - 1.0;             // -1~1
    vec2 stL = st - vec2(offsetX, offsetY); // 오프셋 적용
    vec2 uvL = clamp((stL + 1.0) * 0.5, 0.0, 1.0);

    // ── 오디오 샘플 ───────────────────────────────
    float raw = texture2D(inputAudio, vec2(uvL.x, 0.5)).r;
    float s   = (raw * 2.0 - 1.0) * amplitude;

    float GR = max(glowRadius, 0.01);
    float brightness = 0.0;
    int   style = int(floor(waveStyle + 0.5)); // 반올림 → 정수 스타일

    // ══════════════════════════════════════════════
    //  스타일 0 : Oscilloscope  ─ 기본 파형선
    // ══════════════════════════════════════════════
    if (style == 0) {

        float d1 = abs(stL.y - s);
        brightness += smoothstep(lineWidth, 0.0, d1);
        brightness += exp(-d1 * (22.0 / GR)) * glowStrength * 0.55;
        brightness += exp(-d1 * (6.0  / GR)) * glowStrength * 0.22;

        // 반사 파형
        float d2 = abs(stL.y + s);
        brightness += smoothstep(lineWidth * 0.75, 0.0, d2) * mirrorIntensity;
        brightness += exp(-d2 * (28.0 / GR)) * glowStrength * mirrorIntensity * 0.3;

        // 중앙선
        float cD = abs(stL.y);
        brightness += smoothstep(0.0022, 0.0, cD) * 0.13 * centerLineVis;
        brightness += exp(-cD * 22.0) * 0.04 * centerLineVis;
    }

    // ══════════════════════════════════════════════
    //  스타일 1 : Bars  ─ 세로 막대 (VU 스타일)
    // ══════════════════════════════════════════════
    else if (style == 1) {

        float top = max(0.0, s);
        float bot = min(0.0, s);

        // 막대 내부 반투명 채움
        float inBar   = step(bot, stL.y) * step(stL.y, top);
        float barFade = 1.0 - clamp(abs(stL.y) / max(abs(s), 0.0001), 0.0, 1.0);
        brightness += inBar * barFade * 0.3 * glowStrength;

        // 상단·하단 엣지 발광
        float dE = min(abs(stL.y - top), abs(stL.y - bot));
        brightness += smoothstep(lineWidth, 0.0, dE) * 1.6;
        brightness += exp(-dE * (20.0 / GR)) * glowStrength * 0.7;
        brightness += exp(-dE * (6.0  / GR)) * glowStrength * 0.25;

        // 중앙선
        float cD = abs(stL.y);
        brightness += smoothstep(0.0022, 0.0, cD) * 0.13 * centerLineVis;
    }

    // ══════════════════════════════════════════════
    //  스타일 2 : Dots  ─ 이산 도트 파형
    // ══════════════════════════════════════════════
    else if (style == 2) {

        float spacing = 0.022;
        float nearX   = floor(uvL.x / spacing + 0.5) * spacing;
        float dRaw    = texture2D(inputAudio, vec2(clamp(nearX, 0.0, 1.0), 0.5)).r;
        float dS      = (dRaw * 2.0 - 1.0) * amplitude;

        float dx   = (uvL.x - nearX) * 2.0;
        float dy   = stL.y - dS;
        float dist = sqrt(dx * dx + dy * dy);

        brightness += exp(-dist * dist * 500.0) * 5.0 * glowStrength;
        brightness += exp(-dist * (18.0 / GR))  * glowStrength * 0.5;

        // 미러 도트
        float dy2   = stL.y + dS;
        float dist2 = sqrt(dx * dx + dy2 * dy2);
        brightness += exp(-dist2 * dist2 * 500.0) * 5.0 * glowStrength * mirrorIntensity;
        brightness += exp(-dist2 * (18.0 / GR))   * glowStrength * mirrorIntensity * 0.4;
    }

    // ══════════════════════════════════════════════
    //  스타일 3 : Fill Wave  ─ 채움 파형
    // ══════════════════════════════════════════════
    else if (style == 3) {

        // 중앙선 ~ 파형값 사이 채움
        float filled = 0.0;
        if (s > 0.0001 && stL.y >= 0.0 && stL.y <= s) {
            filled = (1.0 - stL.y / s) * 0.4;
        } else if (s < -0.0001 && stL.y <= 0.0 && stL.y >= s) {
            filled = (1.0 + stL.y / s) * 0.4;
        }
        brightness += filled * glowStrength;

        // 파형 엣지 라인
        float d = abs(stL.y - s);
        brightness += smoothstep(lineWidth, 0.0, d) * 2.0;
        brightness += exp(-d * (25.0 / GR)) * glowStrength * 0.7;
        brightness += exp(-d * (7.0  / GR)) * glowStrength * 0.3;

        // 중앙선
        float cD = abs(stL.y);
        brightness += smoothstep(0.0022, 0.0, cD) * 0.15 * centerLineVis;
    }

    // ══════════════════════════════════════════════
    //  스타일 4 : Radial  ─ 원형 방사형 파형
    // ══════════════════════════════════════════════
    else if (style == 4) {

        float angle   = atan(stL.y, stL.x);
        float normAng = (angle + PI) / (2.0 * PI);

        float rRaw    = texture2D(inputAudio, vec2(normAng, 0.5)).r;
        float rS      = (rRaw * 2.0 - 1.0) * amplitude * 0.35;

        float baseR   = 0.38;
        float targetR = baseR + rS;
        float curR    = length(stL);
        float dR      = abs(curR - targetR);

        brightness += smoothstep(lineWidth, 0.0, dR) * 2.0;
        brightness += exp(-dR * (22.0 / GR)) * glowStrength * 0.6;
        brightness += exp(-dR * (7.0  / GR)) * glowStrength * 0.25;

        // 기준 원 가이드
        float dBase = abs(curR - baseR);
        brightness += exp(-dBase * 40.0) * 0.1 * centerLineVis;
    }

    brightness = clamp(brightness, 0.0, 2.0);

    // ── 색상 합성 ─────────────────────────────────
    vec3 glowTint   = vec3(0.28, 0.52, 1.0);
    vec3 coreTint   = waveColor.rgb;
    float blend     = clamp(brightness * 0.65, 0.0, 1.0);
    vec3 finalColor = mix(glowTint, coreTint, blend) * brightness;

    gl_FragColor = vec4(finalColor, 1.0);
}
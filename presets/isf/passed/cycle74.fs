/*{
    "NAME": "Minimalist_Neon_Ring",
    "CREDIT": "Gemini",
    "CATEGORIES": [
        "Minimalist",
        "Generator"
    ],
    "INPUTS": [
        {
            "NAME": "center",
            "TYPE": "point2D",
            "DEFAULT": [0.5, 0.5]
        },
        {
            "NAME": "radius",
            "TYPE": "float",
            "MIN": 0.05,
            "MAX": 0.4,
            "DEFAULT": 0.2
        },
        {
            "NAME": "thickness",
            "TYPE": "float",
            "MIN": 0.001,
            "MAX": 0.05,
            "DEFAULT": 0.005
        },
        {
            "NAME": "glow",
            "TYPE": "float",
            "MIN": 0.01,
            "MAX": 0.2,
            "DEFAULT": 0.08
        },
        {
            "NAME": "neonColor",
            "TYPE": "color",
            "DEFAULT": [0.0, 0.8, 1.0, 1.0]
        },
        {
            "NAME": "breathingSpeed",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 5.0,
            "DEFAULT": 1.0
        },
        {
            "NAME": "reflection",
            "TYPE": "float",
            "MIN": 0.0,
            "MAX": 1.0,
            "DEFAULT": 0.5
        }
    ]
}*/

void main() {
    // 좌표 정규화 (Aspect Ratio 보정 포함)
    vec2 uv = isf_FragNormCoord;
    float aspect = RENDERSIZE.x / RENDERSIZE.y;
    vec2 p = uv - center;
    p.x *= aspect;

    // 시간에 따른 미세한 숨쉬기 효과 (작은 움직임)
    float pulse = sin(TIME * breathingSpeed) * 0.01;
    float currentRadius = radius + pulse;

    // 링 (Ring) 계산
    float dist = length(p);
    float ringMask = abs(dist - currentRadius) - (thickness * 0.5);
    
    // 네온 글로우 효과
    float glowEffect = exp(-ringMask * (1.0 / glow));
    glowEffect = clamp(glowEffect, 0.0, 1.0);

    // 하단 반사광 효과 (Floor Reflection)
    float floorPos = center.y - radius - 0.1;
    float reflectionMask = 0.0;
    if (uv.y < floorPos) {
        // 반사되는 지점의 거리를 계산
        float distToFloor = floorPos - uv.y;
        float reflectionGlow = exp(-distToFloor * 10.0) * reflection;
        // 좌우 퍼짐 정도
        float horizontalSpread = exp(-abs(p.x) * 5.0);
        reflectionMask = reflectionGlow * horizontalSpread * glowEffect;
    }

    // 최종 색상 조합
    vec3 finalColor = neonColor.rgb * (glowEffect + reflectionMask);
    
    gl_FragColor = vec4(finalColor, 1.0);
}
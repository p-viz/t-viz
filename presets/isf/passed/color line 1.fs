/*
{
    "DESCRIPTION": "Optimized Rotating Lines with More Controls",
    "CREDIT": "",
    "ISFVSN": "2",
    "TYPE": "IMAGE",
    "INPUTS": [
        {
            "NAME": "Rate",
            "TYPE": "float",
            "DEFAULT": 0.5,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "Move",
            "TYPE": "float",
            "DEFAULT": 0.5,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Lines",
            "TYPE": "float",
            "DEFAULT": 10.0,
            "MIN": 1.0,
            "MAX": 40.0
        },
        {
            "NAME": "LineLength",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.1,
            "MAX": 3.0
        },
        {
            "NAME": "LineThickness",
            "TYPE": "float",
            "DEFAULT": 0.03,
            "MIN": 0.001,
            "MAX": 0.1
        },
        {
            "NAME": "BaseColor",
            "TYPE": "color",
            "DEFAULT": [0.36, 0.32, 0.45, 1.0]
        },
        {
            "NAME": "AudioLevel",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "Brightness",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.0,
            "MAX": 3.0
        }
    ]
}
*/

// 2D 회전 함수
vec2 rotate(vec2 v, float a) {
    float c = cos(a);
    float s = sin(a);
    return vec2(v.x * c - v.y * s, v.x * s + v.y * c);
}

// 🔥 [최적화] 4개의 난수를 한 번의 벡터 연산으로 처리 (병목 해소)
vec4 hash4(float n) {
    return fract(sin(vec4(n * 1.11, n * 2.22, n * 3.33, n * 4.44)) * 43758.5453123);
}

float hash(float n) {
    return fract(sin(n) * 43758.5453123);
}

// 🔥 [최적화] 선과 점 사이의 거리 계산식 간소화
float lineDist(vec2 a, vec2 b, vec2 p) {
    vec2 pa = p - a;
    vec2 ba = b - a;
    float t = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * t); 
}

void main() {
    // ISF 내장 정규화 좌표계 사용
    vec2 uv = isf_FragNormCoord;
    uv -= 0.5;
    uv.x *= RENDERSIZE.x / RENDERSIZE.y;

    float L = floor(Lines);
    float dist = 0.0;

    // 반복문 밖으로 공통 연산 분리
    float motion = Move * 6.28318;
    float anim = TIME * Rate * 6.28318;
    
    // 오디오에 반응하는 선의 길이와 두께 연산
    float currentLength = LineLength * (1.0 + AudioLevel * 0.5);
    float currentThickness = LineThickness * (1.0 + AudioLevel * 0.2);

    for (float i = 0.0; i < 40.0; i++) {
        if (i >= L) break;

        float id = i + 1.0;

        // 벡터화된 난수 생성기로 한 번에 4개 값(a.x, a.y, b.x, b.y) 추출
        vec4 rnd = hash4(id);
        
        // 길이를 인풋과 연동
        vec2 a = (rnd.xy - 0.5) * currentLength;
        vec2 b = (rnd.zw - 0.5) * currentLength;

        // 독립적인 움직임 위상
        float m = motion + hash(id) * 6.28318;

        a = rotate(a, m + anim * 0.3);
        b = rotate(b, -m + anim * 0.3);

        // 두께를 인풋과 연동
        dist += currentThickness / (lineDist(a, b, uv) + 0.001);
    }

    // 색상 픽커 인풋(BaseColor)과 밝기 적용
    vec3 col = BaseColor.rgb * dist * Brightness;

    gl_FragColor = vec4(col, 1.0);
}
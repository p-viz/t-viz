/*{
  "CREDIT": "Generative Audio Lines",
  "DESCRIPTION": "Audio reactive morphing lines with color shift for MadMapper",
  "CATEGORIES": ["Generator"],
  "INPUTS": [
    {
      "NAME": "audio_low",
      "TYPE": "float",
      "DEFAULT": 0.0,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "audio_high",
      "TYPE": "float",
      "DEFAULT": 0.0,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "line_count",
      "TYPE": "float",
      "DEFAULT": 15.0,
      "MIN": 2.0,
      "MAX": 50.0
    },
    {
      "NAME": "line_thickness",
      "TYPE": "float",
      "DEFAULT": 0.1,
      "MIN": 0.01,
      "MAX": 0.5
    },
    {
      "NAME": "noise_amount",
      "TYPE": "float",
      "DEFAULT": 0.5,
      "MIN": 0.0,
      "MAX": 2.0
    },
    {
      "NAME": "hue_shift",
      "TYPE": "float",
      "DEFAULT": 0.0,
      "MIN": 0.0,
      "MAX": 1.0
    },
    {
      "NAME": "color_speed",
      "TYPE": "float",
      "DEFAULT": 0.2,
      "MIN": 0.0,
      "MAX": 2.0
    }
  ]
}*/

#define PI 3.14159265359

// --- 2D Random & Noise Functions ---
float hash(vec2 p) {
    vec3 p3  = fract(vec3(p.xyx) * .1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i + vec2(0.0,0.0)), hash(i + vec2(1.0,0.0)), u.x),
               mix(hash(i + vec2(0.0,1.0)), hash(i + vec2(1.0,1.0)), u.x), u.y);
}

// Fractal Brownian Motion (FBM)
float fbm(vec2 p) {
    float value = 0.0;
    float amplitude = 0.5;
    for (int i = 0; i < 4; i++) {
        value += amplitude * noise(p);
        p *= 2.0;
        amplitude *= 0.5;
    }
    return value;
}

// 색상 변환을 위한 HSB to RGB 함수
vec3 hsv2rgb(vec3 c) {
    vec4 K = vec4(1.0, 2.0 / 3.0, 1.0 / 3.0, 3.0);
    vec3 p = abs(fract(c.xxx + K.xyz) * 6.0 - K.www);
    return c.z * mix(K.xxx, clamp(p - K.xxx, 0.0, 1.0), c.y);
}

void main() {
    // 1. 화면 중앙 정렬 및 16:9 비율 보정
    vec2 uv = gl_FragCoord.xy / RENDERSIZE.xy;
    uv = uv * 2.0 - 1.0;
    uv.x *= RENDERSIZE.x / RENDERSIZE.y; 

    // 2. 시간에 따른 움직임과 베이스 오디오(low) 반응
    float t = TIME * 0.3 + (audio_low * 1.5);
    
    // 3. 노이즈를 이용한 공간 왜곡 (Domain Warping)
    // 오디오의 고음(high)이 들어올 때 공간 왜곡이 더 강해지도록 설정
    vec2 warp;
    warp.x = fbm(uv * 1.5 + t);
    warp.y = fbm(uv * 1.5 - t + 100.0);
    
    float current_noise_amount = noise_amount + (audio_high * 1.0);
    vec2 distorted_uv = uv + (warp - 0.5) * current_noise_amount;

    // 4. 등고선(Contour) 형태의 라인 생성
    // 중심으로부터의 거리를 기반으로 파동을 만듭니다.
    float dist = length(distorted_uv);
    float pattern = sin(dist * line_count * PI);
    
    // 두께 조절 (부드러운 안티앨리어싱 적용)
    float line_val = smoothstep(1.0 - line_thickness, 1.0, pattern);

    // 5. 색상 변환 (Color Shift)
    // 위치, 시간, 수동 컨트롤, 오디오 값을 모두 혼합하여 다채로운 색상 생성
    float dynamic_hue = fract(dist * 0.2 + (TIME * color_speed) + hue_shift + (audio_high * 0.3));
    
    // HSB 값을 RGB로 변환 (채도 0.8, 명도 1.0으로 고정하여 선명한 색감 유지)
    vec3 col = hsv2rgb(vec3(dynamic_hue, 0.8, 1.0));
    
    // 라인에 색상 적용
    vec3 final_color = col * line_val;

    // 배경은 검은색, 라인은 발광하는 느낌으로 출력
    gl_FragColor = vec4(final_color, 1.0);
}
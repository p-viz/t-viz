/*
{
  "CATEGORIES": [
    "Generator",
    "Pattern"
  ],
  "DESCRIPTION": "Night city building facade with controllable lights",
  "INPUTS": [
    {
      "NAME": "grid_cols",
      "TYPE": "float",
      "MIN": 4.0,
      "MAX": 64.0,
      "DEFAULT": 16.0,
      "LABEL": "Grid Columns"
    },
    {
      "NAME": "grid_rows",
      "TYPE": "float",
      "MIN": 4.0,
      "MAX": 36.0,
      "DEFAULT": 9.0,
      "LABEL": "Grid Rows"
    },
    {
      "NAME": "light_density",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 1.0,
      "DEFAULT": 0.4,
      "LABEL": "Lights On Ratio"
    },
    {
      "NAME": "flicker_speed",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 5.0,
      "DEFAULT": 0.5,
      "LABEL": "Flicker Speed"
    },
    {
      "NAME": "warmth",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 1.0,
      "DEFAULT": 0.8,
      "LABEL": "Warm Light Ratio"
    },
    {
      "NAME": "window_size",
      "TYPE": "float",
      "MIN": 0.5,
      "MAX": 0.95,
      "DEFAULT": 0.85,
      "LABEL": "Window Size"
    }
  ]
}
*/

// 난수 생성 함수 (각 방의 상태를 무작위로 결정하기 위해 사용)
float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

void main() {
    vec2 uv = isf_FragNormCoord.xy;

    // 16:9 비율 유지를 위한 화면 비율 보정
    // 기본값이 16(cols) x 9(rows) 이므로, 창문들이 정사각형에 가깝게 유지됩니다.
    float aspect = RENDERSIZE.x / RENDERSIZE.y;
    // 16:9(1.777) 기준에서 해상도가 바뀌어도 창문 비율이 깨지지 않게 보정
    vec2 st = vec2(uv.x * grid_cols * (aspect / 1.7777), uv.y * grid_rows);
    
    vec2 cell = floor(st);       // 현재 픽셀이 속한 방(Cell)의 ID
    vec2 fractSt = fract(st);    // 방 내부의 로컬 좌표 (0.0 ~ 1.0)

    // 1. 창문 영역과 외벽(건물) 분리
    vec2 margin = vec2((1.0 - window_size) * 0.5);
    vec2 inWindow = step(margin, fractSt) * step(fractSt, 1.0 - margin);
    float isWindow = inWindow.x * inWindow.y;

    // 2. 다양한 형태의 창틀(Frame) 생성 (이미지 디테일 구현)
    float frameType = hash(cell + 10.0);
    float frame = 0.0;
    if (frameType < 0.3) {
        // 세로 창틀만
        frame = step(0.47, fractSt.x) * step(fractSt.x, 0.53);
    } else if (frameType < 0.6) {
        // 가로 창틀만
        frame = step(0.47, fractSt.y) * step(fractSt.y, 0.53);
    } else {
        // 십자형 창틀
        frame = step(0.47, fractSt.x) * step(fractSt.x, 0.53) + step(0.47, fractSt.y) * step(fractSt.y, 0.53);
    }
    frame = clamp(frame, 0.0, 1.0);
    
    // 창틀 부분은 불빛이 나오지 않게 처리
    isWindow *= (1.0 - frame);

    // 3. 불빛(Lights) 제어 로직
    float randProb = hash(cell + vec2(1.0, 2.0)); // 불이 켜질 확률
    float randColor = hash(cell + vec2(3.0, 4.0)); // 색상 결정
    float randFlicker = hash(cell + vec2(5.0, 6.0)); // 깜빡임 속도 오프셋

    float lightOn = 0.0;
    
    // light_density 인풋값에 따라 불이 켜지는 방의 개수가 결정됨
    if (randProb < light_density) {
        lightOn = 1.0;
        
        // 켜진 방 중 약 20%는 시간에 따라 불이 꺼졌다 켜졌다(Flicker) 함
        if (hash(cell) < 0.2) {
            float flicker = sin(TIME * flicker_speed * randFlicker * 8.0);
            lightOn = step(0.0, flicker);
        }
    }

    // 4. 색상(Colors) 지정
    vec3 wallColor = vec3(0.06, 0.14, 0.20); // 짙은 청록/네이비색 건물 외벽
    vec3 darkWindowColor = vec3(0.02, 0.06, 0.10); // 꺼진 창문의 어두운 색

    // 따뜻한 색상(주황/노랑)과 차가운 색상(형광녹색/청록) 팔레트
    vec3 warmCol = mix(vec3(1.0, 0.4, 0.0), vec3(1.0, 0.8, 0.3), hash(cell * 2.0));
    vec3 coolCol = mix(vec3(0.1, 0.8, 0.6), vec3(0.3, 1.0, 0.8), hash(cell * 3.0));
    
    // warmth 인풋값에 따라 두 색상의 비율을 혼합
    vec3 litWindowColor = mix(coolCol, warmCol, step(1.0 - warmth, randColor));

    // 방 안에 은은한 그라데이션을 주어 공간감을 형성 (위쪽이 살짝 더 어둡게)
    litWindowColor *= mix(0.6, 1.2, fractSt.y);

    // 5. 최종 합성
    vec3 finalColor = wallColor;
    if (isWindow > 0.0) {
        finalColor = mix(darkWindowColor, litWindowColor, lightOn);
    }

    gl_FragColor = vec4(finalColor, 1.0);
}
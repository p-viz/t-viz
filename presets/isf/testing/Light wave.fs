/*{
  "DESCRIPTION": "plasmaglobe",
  "CREDIT": "nimitz",
  "CATEGORIES": [
    "LiCHTPiRATEN"
  ],
  "INPUTS": [
    {
      "NAME": "image",
      "TYPE": "image"
    },
    {
      "NAME": "timeSpeed",
      "LABEL": "Time Speed",
      "TYPE": "float",
      "MIN": 0,
      "MAX": 20,
      "DEFAULT": 1.1
    },
    {
      "NAME": "pos",
      "TYPE": "point2D",
      "DEFAULT": [0, 0],
      "MIN": [0, 0],
      "MAX": [1, 1]
    },
    {
      "NAME": "NUM_RAYS",
      "LABEL": "Num Rays",
      "TYPE": "float",
      "MIN": 1,
      "MAX": 20,
      "DEFAULT": 13
    },
    {
      "NAME": "VOLUMETRIC_STEPS",
      "LABEL": "Volumetric Steps",
      "TYPE": "float",
      "MIN": 1,
      "MAX": 20,
      "DEFAULT": 19
    },
    {
      "NAME": "MAX_ITER",
      "LABEL": "Max Iterations",
      "TYPE": "float",
      "MIN": 1,
      "MAX": 50,
      "DEFAULT": 35
    },
    {
      "NAME": "FAR",
      "LABEL": "Far Clip",
      "TYPE": "float",
      "MIN": 0,
      "MAX": 10,
      "DEFAULT": 6
    },
    {
      "NAME": "globeSize",
      "LABEL": "Globe Size",
      "TYPE": "float",
      "MIN": 0.1,
      "MAX": 3.0,
      "DEFAULT": 1.0
    },
    {
      "NAME": "rayThickness",
      "LABEL": "Ray Thickness",
      "TYPE": "float",
      "MIN": 0.001,
      "MAX": 0.05,
      "DEFAULT": 0.011
    },
    {
      "NAME": "animSpeed",
      "LABEL": "Anim Speed",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 5.0,
      "DEFAULT": 1.0
    },
    {
      "NAME": "brightness",
      "LABEL": "Brightness",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 3.0,
      "DEFAULT": 1.3
    },
    {
      "NAME": "saturation",
      "LABEL": "Saturation",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 3.0,
      "DEFAULT": 1.0
    },
    {
      "NAME": "hueShift",
      "LABEL": "Hue Shift",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 6.2832,
      "DEFAULT": 0.0
    },
    {
      "NAME": "rayColorShift",
      "LABEL": "Ray Color Shift",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 6.2832,
      "DEFAULT": 3.94
    },
    {
      "NAME": "bgColorR",
      "LABEL": "BG Red",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 0.1,
      "DEFAULT": 0.0125
    },
    {
      "NAME": "bgColorG",
      "LABEL": "BG Green",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 0.1,
      "DEFAULT": 0.0
    },
    {
      "NAME": "bgColorB",
      "LABEL": "BG Blue",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 0.1,
      "DEFAULT": 0.025
    },
    {
      "NAME": "glowInner",
      "LABEL": "Glow Inner",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 1.0,
      "DEFAULT": 0.12
    },
    {
      "NAME": "glowOuter",
      "LABEL": "Glow Outer",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 1.0,
      "DEFAULT": 0.55
    },
    {
      "NAME": "noiseIntensity",
      "LABEL": "Noise Intensity",
      "TYPE": "float",
      "MIN": 0.0,
      "MAX": 2.0,
      "DEFAULT": 1.1
    }
  ]
}*/

// 루프 바운드는 반드시 상수로 고정 (GLSL 제약)
#define MAX_FLOW_ITER     5
#define MAX_SINS_ITER     3
#define MAX_MARCH_ITER    50
#define MAX_VMARCH_ITER   20
#define MAX_RAYS_ITER     21

mat2 mm2(in float a){ float c = cos(a), s = sin(a); return mat2(c,-s,s,c); }

// float 버전 noise (1D 텍스처 룩업)
float noiseF(in float x){ return texture2D(image, vec2(x*.01,1.)).x; }

float hash(float n){ return fract(sin(n)*43758.5453); }

// vec3 버전 noise (iq 3D noise)
float noise(in vec3 p)
{
    vec3 ip = floor(p);
    vec3 f = fract(p);
    f = f*f*(3.0-2.0*f);
    vec2 uv = (ip.xy+vec2(37.0,17.0)*ip.z) + f.xy;
    vec2 rg = texture2D(image, (uv+0.5)/256.0, -100.0).yx;
    return mix(rg.x, rg.y, f.z);
}

mat3 m3 = mat3(
     0.00,  0.80,  0.60,
    -0.80,  0.36, -0.48,
    -0.60, -0.48,  0.64
);

float flow(in vec3 p, in float t, in float T)
{
    float z = 2.;
    float rz = 0.;
    vec3 bp = p;
    for (int i = 1; i < MAX_FLOW_ITER; i++)
    {
        p += T * 0.1;
        rz += (sin(noise(p + t*0.8) * 6.) * 0.5 + 0.5) / z;
        p = mix(bp, p, 0.6);
        z *= 2.;
        p *= 2.01;
        p *= m3;
    }
    return rz;
}

float sins(in float x, in float T)
{
    float rz = 0.;
    float z = 2.;
    for (int i = 0; i < MAX_SINS_ITER; i++)
    {
        rz += abs(fract(x*1.4) - 0.5) / z;
        x *= 1.3;
        z *= 1.15;
        x -= T * 0.65 * z;
    }
    return rz;
}

float segm(vec3 p, vec3 a, vec3 b)
{
    vec3 pa = p - a;
    vec3 ba = b - a;
    float h = clamp(dot(pa,ba)/dot(ba,ba), 0.0, 1.);
    return length(pa - ba*h) * 0.5;
}

vec3 path(in float i, in float d, in float T)
{
    vec3 en = vec3(0.,0.,1.);
    float sns2 = sins(d + i*0.5, T) * 0.22;
    float sns  = sins(d + i*0.6, T) * 0.21;
    en.xz *= mm2((hash(i*10.569)-.5)*6.2 + sns2);
    en.xy *= mm2((hash(i*4.732 )-.5)*6.2 + sns );
    return en;
}

vec2 map(vec3 p, float i, float T)
{
    float lp = length(p);
    vec3 bg = vec3(0.);
    vec3 en = path(i, lp, T);
    float ins  = smoothstep(0.11, .46, lp);
    float outs = .15 + smoothstep(.0, .15, abs(lp - 1.));
    p *= ins * outs;
    float id = ins * outs;
    float rz = segm(p, bg, en) - rayThickness;
    return vec2(rz, id);
}

float march(in vec3 ro, in vec3 rd, in float startf, in float maxd, in float j, in float T)
{
    float precis = 0.001;
    float h = 0.5;
    float d = startf;
    for (int i = 0; i < MAX_MARCH_ITER; i++)
    {
        if (float(i) >= MAX_ITER) break;   // uniform으로 실제 반복 제어
        if (abs(h) < precis || d > maxd) break;
        d += h * 1.2;
        h = map(ro + rd*d, j, T).x;
    }
    return d;
}

// HSV <-> RGB 변환
vec3 rgb2hsv(vec3 c)
{
    vec4 K = vec4(0.0, -1.0/3.0, 2.0/3.0, -1.0);
    vec4 p = mix(vec4(c.bg, K.wz), vec4(c.gb, K.xy), step(c.b, c.g));
    vec4 q = mix(vec4(p.xyw, c.r), vec4(c.r, p.yzx), step(p.x, c.r));
    float d = q.x - min(q.w, q.y);
    float e = 1.0e-10;
    return vec3(abs(q.z + (q.w - q.y)/(6.0*d+e)), d/(q.x+e), q.x);
}
vec3 hsv2rgb(vec3 c)
{
    vec4 K = vec4(1.0, 2.0/3.0, 1.0/3.0, 3.0);
    vec3 p = abs(fract(c.xxx + K.xyz) * 6.0 - K.www);
    return c.z * mix(K.xxx, clamp(p - K.xxx, 0.0, 1.0), c.y);
}
vec3 adjustColor(vec3 col)
{
    vec3 hsv = rgb2hsv(col);
    hsv.x = fract(hsv.x + hueShift / 6.2832);
    hsv.y = clamp(hsv.y * saturation, 0.0, 1.0);
    return hsv2rgb(hsv);
}

vec3 vmarch(in vec3 ro, in vec3 rd, in float j, in vec3 orig, in float T)
{
    vec3 p = ro;
    vec2 r = vec2(0.);
    vec3 sum = vec3(0);
    for (int i = 0; i < MAX_VMARCH_ITER; i++)
    {
        if (float(i) >= VOLUMETRIC_STEPS) break;  // uniform으로 실제 반복 제어
        r = map(p, j, T);
        p += rd * 0.03;
        float lp = length(p);
        vec3 col = sin(vec3(1.05,2.5,1.52) * rayColorShift + r.y) * 0.85 + 0.4;
        col.rgb *= smoothstep(.0, .015, -r.x);
        col *= smoothstep(0.04, .2, abs(lp - 1.1*globeSize));
        col *= smoothstep(0.1, .34, lp);
        // float noise 호출은 noiseF 사용
        sum += abs(col) * 5. * (1.2 - noiseF(lp*2. + j*13. + T*5.) * noiseIntensity)
               / (log(distance(p, orig) - 2.) + .75);
    }
    return sum;
}

vec2 iSphere2(in vec3 ro, in vec3 rd)
{
    vec3 oc = ro;
    float b = dot(oc, rd);
    float c = dot(oc,oc) - 1.;
    float h = b*b - c;
    if (h < 0.0) return vec2(-1.);
    return vec2((-b - sqrt(h)), (-b + sqrt(h)));
}

void main(void)
{
    // 유효 시간 계산 (uniform 'time'을 쓰지 않고 timeSpeed * animSpeed 사용)
    float T = timeSpeed * animSpeed;

    vec2 p = gl_FragCoord.xy / RENDERSIZE.xy - 0.5;
    p.x *= RENDERSIZE.x / RENDERSIZE.y;
    vec2 um = pos.xy / RENDERSIZE.xy - 0.5;

    // 카메라
    vec3 ro = vec3(0., 0., 5. / globeSize);
    vec3 rd = normalize(vec3(p * 0.7, -1.5));
    mat2 mx = mm2(T * 0.4 + um.x * 6.);
    mat2 my = mm2(T * 0.3 + um.y * 6.);
    ro.xz *= mx; rd.xz *= mx;
    ro.xy *= my; rd.xy *= my;

    vec3 bro = ro;
    vec3 brd = rd;

    vec3 col = vec3(bgColorR, bgColorG, bgColorB);

    for (int ji = 1; ji < MAX_RAYS_ITER; ji++)
    {
        float j = float(ji);
        if (j > NUM_RAYS) break;   // uniform으로 실제 광선 수 제어

        ro = bro;
        rd = brd;
        mat2 mm = mm2((T * 0.1 + ((j + 1.) * 5.1)) * j * 0.25);
        ro.xy *= mm; rd.xy *= mm;
        ro.xz *= mm; rd.xz *= mm;
        float rz = march(ro, rd, 2.5, FAR, j, T);
        if (rz >= FAR) continue;
        vec3 rpos = ro + rz * rd;
        col = max(col, vmarch(rpos, rd, j, bro, T));
    }

    ro = bro;
    rd = brd;
    vec2 sph = iSphere2(ro, rd);

    if (sph.x > 0.)
    {
        vec3 pos2  = ro + rd * sph.x;
        vec3 pos2b = ro + rd * sph.y;
        vec3 rf  = reflect(rd, pos2 );
        vec3 rf2 = reflect(rd, pos2b);
        float nz  = (-log(abs(flow(rf  * 1.2,  T, T) - 0.01)));
        float nz2 = (-log(abs(flow(rf2 * 1.2, -T, T) - 0.01)));
        col += (0.1 * nz  * nz  * vec3(glowInner, glowInner, 0.5     ) +
                0.05* nz2 * nz2 * vec3(glowOuter,  0.2,      glowOuter)) * 0.8;
    }

    col = adjustColor(col);
    gl_FragColor = vec4(col * brightness, 1.0);
}
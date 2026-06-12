/*{
    "DESCRIPTION": "Neon Spatial Line Field - original ISF generator for MadMapper",
    "CREDIT": "Original shader generated for live visual performance",
    "CATEGORIES": ["Generator", "Lines", "3D", "Minimal", "Neon"],
    "INPUTS": [
        {
            "NAME": "Line_Count",
            "TYPE": "float",
            "DEFAULT": 64.0,
            "MIN": 16.0,
            "MAX": 160.0
        },
        {
            "NAME": "Line_Width",
            "TYPE": "float",
            "DEFAULT": 0.012,
            "MIN": 0.001,
            "MAX": 0.06
        },
        {
            "NAME": "Glow",
            "TYPE": "float",
            "DEFAULT": 0.75,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Brightness",
            "TYPE": "float",
            "DEFAULT": 1.25,
            "MIN": 0.0,
            "MAX": 3.0
        },
        {
            "NAME": "Contrast",
            "TYPE": "float",
            "DEFAULT": 1.25,
            "MIN": 0.2,
            "MAX": 3.0
        },
        {
            "NAME": "Speed",
            "TYPE": "float",
            "DEFAULT": 0.18,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Rotation_Speed",
            "TYPE": "float",
            "DEFAULT": 0.25,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Zoom",
            "TYPE": "float",
            "DEFAULT": 1.15,
            "MIN": 0.2,
            "MAX": 4.0
        },
        {
            "NAME": "Depth",
            "TYPE": "float",
            "DEFAULT": 0.85,
            "MIN": 0.0,
            "MAX": 2.0
        },
        {
            "NAME": "Twist",
            "TYPE": "float",
            "DEFAULT": 0.65,
            "MIN": -3.0,
            "MAX": 3.0
        },
        {
            "NAME": "Turbulence",
            "TYPE": "float",
            "DEFAULT": 0.18,
            "MIN": 0.0,
            "MAX": 1.5
        },
        {
            "NAME": "Reveal",
            "TYPE": "float",
            "DEFAULT": 1.0,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "X_Shift",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -2.0,
            "MAX": 2.0
        },
        {
            "NAME": "Y_Shift",
            "TYPE": "float",
            "DEFAULT": 0.0,
            "MIN": -2.0,
            "MAX": 2.0
        },
        {
            "NAME": "Scanline",
            "TYPE": "float",
            "DEFAULT": 0.18,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "Vignette",
            "TYPE": "float",
            "DEFAULT": 0.45,
            "MIN": 0.0,
            "MAX": 1.0
        },
        {
            "NAME": "Color_A",
            "TYPE": "color",
            "DEFAULT": [0.08, 0.45, 1.0, 1.0]
        },
        {
            "NAME": "Color_B",
            "TYPE": "color",
            "DEFAULT": [1.0, 0.08, 0.75, 1.0]
        },
        {
            "NAME": "Color_C",
            "TYPE": "color",
            "DEFAULT": [0.65, 1.0, 0.18, 1.0]
        },
        {
            "NAME": "Background_Color",
            "TYPE": "color",
            "DEFAULT": [0.01, 0.015, 0.055, 1.0]
        },
        {
            "NAME": "Background_Brightness",
            "TYPE": "float",
            "DEFAULT": 0.55,
            "MIN": 0.0,
            "MAX": 2.0
        }
    ]
}*/

#define PI 3.14159265359
#define MAX_LINES 180

mat2 rot2(float a)
{
    float c = cos(a);
    float s = sin(a);
    return mat2(c, -s, s, c);
}

vec3 palette(float t)
{
    t = fract(t);
    
    vec3 col;
    if (t < 0.33) {
        col = mix(Color_A.rgb, Color_B.rgb, smoothstep(0.0, 0.33, t));
    } else if (t < 0.66) {
        col = mix(Color_B.rgb, Color_C.rgb, smoothstep(0.33, 0.66, t));
    } else {
        col = mix(Color_C.rgb, Color_A.rgb, smoothstep(0.66, 1.0, t));
    }
    
    return col;
}

vec3 pathPoint(float t)
{
    float time = TIME * Speed;
    
    float a = t * PI * 2.0;
    float b = t * PI * 6.0;
    
    vec3 p;
    
    p.x = sin(a + time * 0.85) * 0.85;
    p.y = cos(a * 1.5 - time * 0.65) * 0.65;
    p.z = sin(b + time * 0.45) * Depth;
    
    float grid = floor(t * 12.0);
    float snap = fract(t * 12.0);
    
    vec3 q;
    q.x = mix(-0.9, 0.9, fract(grid * 0.37));
    q.y = mix(-0.7, 0.7, fract(grid * 0.61));
    q.z = mix(-0.9, 0.9, fract(grid * 0.23));
    
    p = mix(p, q, 0.38);
    
    float wobble = Turbulence;
    p.x += sin(t * 37.0 + time * 2.3) * 0.08 * wobble;
    p.y += cos(t * 29.0 - time * 1.7) * 0.08 * wobble;
    p.z += sin(t * 41.0 + time * 1.2) * 0.12 * wobble;
    
    float twistAmount = Twist * p.z;
    p.xy = rot2(twistAmount) * p.xy;
    
    return p;
}

vec2 projectPoint(vec3 p)
{
    float cam = 3.2;
    float perspective = cam / (cam + p.z);
    
    vec2 q = p.xy * perspective;
    q *= Zoom;
    q += vec2(X_Shift, Y_Shift);
    
    return q;
}

float distToSegment(vec2 p, vec2 a, vec2 b)
{
    vec2 pa = p - a;
    vec2 ba = b - a;
    float h = clamp(dot(pa, ba) / max(dot(ba, ba), 0.0001), 0.0, 1.0);
    return length(pa - ba * h);
}

void main()
{
    vec2 uv = gl_FragCoord.xy / RENDERSIZE.xy;
    vec2 p = uv * 2.0 - 1.0;
    p.x *= RENDERSIZE.x / RENDERSIZE.y;
    
    float time = TIME * Rotation_Speed;
    
    p = rot2(time * 0.18) * p;
    
    vec3 bg = Background_Color.rgb * Background_Brightness;
    
    float radial = length(p);
    bg += palette(0.58 + radial * 0.2 + TIME * 0.02) * exp(-radial * 2.4) * 0.12;
    
    vec3 finalColor = bg;
    
    float lineAmount = 0.0;
    float glowAmount = 0.0;
    vec3 lineColor = vec3(0.0);
    
    float count = clamp(Line_Count, 8.0, float(MAX_LINES));
    float visibleCount = count * Reveal;
    
    for (int i = 0; i < MAX_LINES; i++)
    {
        float fi = float(i);
        
        if (fi >= visibleCount) {
            break;
        }
        
        float t1 = fi / count;
        float t2 = (fi + 1.0) / count;
        
        vec3 a3 = pathPoint(t1);
        vec3 b3 = pathPoint(t2);
        
        float rotA = time + sin(TIME * 0.11) * 0.25;
        
        a3.xz = rot2(rotA * 0.7) * a3.xz;
        b3.xz = rot2(rotA * 0.7) * b3.xz;
        
        a3.yz = rot2(rotA * 0.45) * a3.yz;
        b3.yz = rot2(rotA * 0.45) * b3.yz;
        
        vec2 a = projectPoint(a3);
        vec2 b = projectPoint(b3);
        
        float d = distToSegment(p, a, b);
        
        float depthFade = 0.55 + 0.45 * smoothstep(-1.2, 1.2, (a3.z + b3.z) * 0.5);
        float pulse = 0.75 + 0.25 * sin(TIME * 2.0 + fi * 0.17);
        
        float core = 1.0 - smoothstep(0.0, Line_Width, d);
        float halo = exp(-d * 38.0) * Glow;
        float wideHalo = exp(-d * 10.0) * Glow * 0.22;
        
        vec3 c = palette(t1 + TIME * 0.035 + a3.z * 0.15);
        c *= depthFade * pulse;
        
        lineAmount += core;
        glowAmount += halo + wideHalo;
        lineColor += c * (core * 1.35 + halo * 0.75 + wideHalo * 0.35);
    }
    
    finalColor += lineColor;
    
    float centerLight = exp(-length(p) * 3.0) * 0.22 * Glow;
    finalColor += palette(TIME * 0.025) * centerLight;
    
    float scan = 0.5 + 0.5 * sin((uv.y * RENDERSIZE.y) * 0.8);
    finalColor *= mix(1.0, 0.82 + scan * 0.18, Scanline);
    
    float vig = smoothstep(1.55, 0.15, length(p));
    finalColor *= mix(1.0, vig, Vignette);
    
    finalColor *= Brightness;
    finalColor = pow(max(finalColor, vec3(0.0)), vec3(1.0 / max(Contrast, 0.001)));
    
    gl_FragColor = vec4(finalColor, 1.0);
}
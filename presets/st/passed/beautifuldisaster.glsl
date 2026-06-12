//
//         _                 _
//        | |               (_)
//     ___| |   ___   ___    _    ___   _ __
//    / __  |  / _ \ / __|  | |  / __| | '_ \
//   | (_|  | |  __/ \__ \  | |  \__ \ | | | |
//    \__,__|  \___| |___/  |_|  |___/ |_| |_|
//
// Raymarched 3D "beautiful disaster"
// Music (iChannel0) | Mic (iChannel1) | Mouse (iMouse)
//
// If you need customization for VJing, art installations or concerts contact me at desisn.com.

/*
Copyright (c) 2026 desisn.com

This shader is licensed under CC BY-NC 4.0.
You may use, copy, modify, and share it for non-commercial purposes only, with attribution.
Commercial use is not allowed unless you obtain prior written permission from desisn.com.
License: https://creativecommons.org/licenses/by-nc/4.0/
Contact for commercial licensing: nils@desisn.com
*/

#define MAX_STEPS 80      
#define MAX_DIST 18.0     
#define SURF_DIST 0.002

// Globals
vec3 volGlow = vec3(0.0);
float g_bass = 0.0;
float g_treble = 0.0;
float g_mic = 0.0;

// --- Cosine Gradient Palette (Iridescent Metal) ---
// Generates smooth, continuous color shifts
vec3 getGradient(float t) {
    vec3 a = vec3(0.5, 0.5, 0.5);
    vec3 b = vec3(0.5, 0.5, 0.5);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.00, 0.33, 0.67); // Shifts through red, green, blue
    return a + b * cos(6.28318 * (c * t + d));
}

float smax(float a, float b, float k) {
    float h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(a, b, h) + k * h * (1.0 - h);
}

// --- 3D Signed Distance Field (SDF) ---
vec2 map(vec3 pos) {
    // Dynamic bounds based on chaos
    float boundsDist = abs(pos.y) - (1.5 + g_bass * 0.2); 
    if (boundsDist > 0.1) return vec2(boundsDist, 0.0);

    // 1. 3D DOMAIN TWIST (More 3D Effects)
    // The space twists around the Y axis, modified by time and bass
    float twistAmount = pos.y * (0.5 + sin(iTime * 0.3) * 0.3) + (g_bass * 0.5);
    vec2 p = pos.xz;
    p *= mat2(cos(twistAmount), sin(twistAmount), -sin(twistAmount), cos(twistAmount));
    
    // 2. CHAOTIC WANDERING (Completely Random)
    float ttm = cos(sin(iTime/4.0))*6.2831 + (g_treble * 0.1) + iTime * 0.1; 
    p *= mat2(cos(ttm), sin(ttm), -sin(ttm), cos(ttm));
    
    // The fractal seed now orbits erratically
    vec2 wander = vec2(sin(iTime*1.1)*cos(iTime*0.7), cos(iTime*1.3)*sin(iTime*0.5)) * 0.3;
    
    float zm = (10.0 + sin(iTime/3.0)*4.0) - (g_bass * 0.1); 
    vec2 cc = vec2(-0.577, 0.577) + p/zm + wander; // Chaotic seed injected here

    vec2 z = vec2(0), dz = vec2(0);
    
    const int iter = 28; 
    int ik = iter; 
    
    for(int k=0; k<iter; k++){
        dz = mat2(z, -z.y, z.x)*dz*2.0 + vec2(1, 0); 
        z =  mat2(z, -z.y, z.x)*z + cc;
        if(dot(z, z) > 100.0){ ik = k; break; }
    }
    
    float d2 = sqrt(1.0/max(length(dz), 0.0001)) * log(dot(z, z)) * zm * 0.05;
    
    // Extrusion height now randomly shifts based on time and audio
    float heightExtrusion = 0.05 + float(ik) * (0.02 + sin(iTime)*0.01 + g_bass * 0.01); 
    
    vec2 w = vec2(d2 - 0.15, abs(pos.y) - heightExtrusion);
    float d3 = min(max(w.x, w.y), 0.0) + length(max(w, 0.0));
    
    vec2 tuv = z/100.0; 
    float tm = (-ttm*12.0);
    tuv *= mat2(cos(tm), sin(tm), -sin(tm), cos(tm));
    tuv = mod(tuv, 1.0/8.0) - 1.0/16.0; 
    
    // Randomize which shape gets carved based on wandering position
    float shapeID = mod(float(ik) + iTime * 2.0, 4.0);
    float patDist = 1.0;
    
    if (shapeID < 1.0) {
        float r = length(tuv); patDist = min(abs(r - 1.0/32.0), abs(r - 1.0/16.0));
    } else if (shapeID < 2.0) {
        vec2 tp = tuv; tp.y = -tp.y; patDist = max(abs(tp.x)*0.866 - tp.y*0.5, tp.y);
    } else if (shapeID < 3.0) {
        float l1 = abs(tuv.x * 0.866 + tuv.y * 0.5); float l2 = abs(tuv.x * -0.5 + tuv.y * 0.866 + 0.01);
        patDist = min(l1, l2);
    } else {
        patDist = length(tuv) - 1.0/40.0;
    }
    
    float carveDist = patDist * zm * 1.5 - 0.05;
    d3 = smax(d3, -carveDist, 0.06); 
    
    return vec2(d3 * 0.55, float(ik)); 
}

// --- Normal Calculation ---
vec3 calcNormal(vec3 p) {
    vec2 e = vec2(0.002, 0.0);
    return normalize(vec3(
        map(p + e.xyy).x - map(p - e.xyy).x,
        map(p + e.yxy).x - map(p - e.yxy).x,
        map(p + e.yyx).x - map(p - e.yyx).x
    ));
}

// Main Render
void mainImage( out vec4 fragColor, in vec2 fragCoord ) {
    vec2 uv = (fragCoord - 0.5 * iResolution.xy) / iResolution.y;

    // --- AUDIO SAMPLING ---
    g_bass = (texture(iChannel0, vec2(0.01, 0.25)).x + texture(iChannel0, vec2(0.03, 0.25)).x) * 0.5;
    g_treble = texture(iChannel0, vec2(0.80, 0.25)).x;
    g_mic    = texture(iChannel1, vec2(0.10, 0.25)).x; 

    // --- MOUSE & CAMERA ---
    float camRadius = 2.2 + sin(iTime * 0.2) * 0.5; // Camera slowly zooms in and out randomly
    float rotYaw = iTime * 0.3; 
    float rotPitch = 0.6 + sin(iTime * 0.5) * 0.2; // Camera dips up and down
    
    if(iMouse.z > 0.0) {
        vec2 m = iMouse.xy / iResolution.xy;
        rotYaw = (m.x - 0.5) * 6.28; 
        rotPitch = (m.y - 0.5) * 3.14 + 0.5; 
    }
    
    vec3 ro = vec3(sin(rotYaw) * camRadius, 1.0 + rotPitch, cos(rotYaw) * camRadius);
    vec3 ta = vec3(0.0, -0.5, 0.0); 
    
    vec3 cw = normalize(ta - ro);
    vec3 cu = normalize(cross(cw, vec3(0.0, 1.0, 0.0)));
    vec3 cv = cross(cu, cw);
    vec3 rd = normalize(uv.x * cu + uv.y * cv + 1.2 * cw); // Wider FOV

    float t = 0.0;
    float matID = 0.0;
    
    // --- RAYMARCHING ---
    for(int i=0; i<MAX_STEPS; i++) {
        vec3 p = ro + rd * t;
        vec2 res = map(p);
        
        if(res.x < 0.05) {
            float pulse = 1.0 + pow(g_mic, 2.0) * 10.0 + g_bass * 1.5; 
            // Core glows randomly cycle through the gradient
            volGlow += getGradient(iTime * 0.5 + res.y * 0.1) * (0.003 / (0.01 + abs(res.x))) * pulse;
        }

        if(res.x < SURF_DIST) { matID = res.y; break; }
        if(t > MAX_DIST) break;
        t += res.x;
    }

    vec3 bgFog = vec3(0.0, 0.0, 0.0); 
    vec3 col = bgFog;

    if (t < MAX_DIST) {
        vec3 p = ro + rd * t;
        vec3 n = calcNormal(p);
        
        vec3 lightPos = vec3(sin(iTime*2.0)*4.0, 5.0, cos(iTime*1.5)*4.0);
        vec3 l = normalize(lightPos - p);
        vec3 v = normalize(ro - p);
        vec3 h = normalize(l + v);
        vec3 ref = reflect(-v, n); 
        
        float shadow = 1.0;
        if(map(p + l * 0.05).x < 0.01) shadow = 0.1;
        
        // 3. IRIDESCENT METALLIC GRADIENT
        // Color is determined by time, 3D height, viewing angle, and fractal iteration
        float iridescenceIndex = iTime * 0.1 + p.y * 1.5 + matID * 0.05 - dot(n, v) * 0.5;
        vec3 albedo = getGradient(iridescenceIndex);
        
        float fresnel = pow(clamp(1.0 - dot(n, v), 0.0, 1.0), 5.0);
        
        // The metal reflects its own gradient plus white at glancing angles
        vec3 specColor = mix(albedo, vec3(1.0), fresnel);
        
        vec3 envLight = mix(vec3(0.0, 0.05, 0.1), vec3(1.5), smoothstep(-0.2, 1.0, ref.y));
        envLight += albedo * max(0.0, -ref.y) * 0.8; 
        
        float specHighlight = pow(max(dot(n, h), 0.0), 90.0) * 4.0; 
        
        vec3 diffuse = albedo * max(dot(n, l), 0.0) * 0.1; // Mostly reflective, little diffuse
        vec3 reflection = envLight * specColor * 1.8;        
        
        col = (diffuse + reflection + specHighlight) * shadow;
        
        float ao = clamp(map(p + n * 0.15).x * 6.0, 0.1, 1.0);
        col *= ao;
        
        col = mix(col, bgFog, smoothstep(MAX_DIST * 0.4, MAX_DIST, t));
    }

    col += volGlow * 0.05;

    // 4. CHROMATIC ABERRATION (More 3D Lens Effect)
    vec2 q = fragCoord / iResolution.xy;
    float distToCenter = length(q - 0.5);
    vec3 caShift = vec3(0.01, 0.0, -0.01) * distToCenter * 0.5; // Red/Blue color shifting
    
    col.r *= 1.0 + caShift.r;
    col.b *= 1.0 + caShift.b;

    col *= pow(16.0 * q.x * q.y * (1.0 - q.x) * (1.0 - q.y), 0.25); 
    col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
    
    fragColor = vec4(col, 1.0);
}
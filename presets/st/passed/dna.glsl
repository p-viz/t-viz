// DNA in the mix :-)
// 
//
//         _                 _
//        | |               (_)
//     ___| |   ___   ___    _    ___   _ __
//    / __  |  / _ \ / __|  | |  / __| | '_ \
//   | (_|  | |  __/ \__ \  | |  \__ \ | | | |
//    \__,__|  \___| |___/  |_|  |___/ |_| |_|
//
//
// If you need customization for VJing, art installations or concerts contact my at desisn.com.

/*
Copyright (c) 2026 desisn.com

This shader is licensed under CC BY-NC 4.0.
You may use, copy, modify, and share it for non-commercial purposes only, with attribution.
Commercial use is not allowed unless you obtain prior written permission from desisn.com.
License: https://creativecommons.org/licenses/by-nc/4.0/
Contact for commercial licensing: nils@desisn.com
*/


// --- SHADERTOY 3D AUDIO-REACTIVE DNA (ULTRA SMOOTH) ---
// Instructions: 
// 1. iChannel0 -> Audio/Music
// 2. iChannel1 -> Misc/Mic

// 2D Rotation Matrix
mat2 rot(float a) {
    float s = sin(a), c = cos(a);
    return mat2(c, -s, s, c);
}

// 3D Distance Field Mapping
vec2 map(vec3 p) {
    vec3 pOrig = p;
    
    // 1. STABILIZED TWIST
    // The twist is now constant and smooth. No audio data here to prevent screen-shaking.
    float twist = p.z * 0.8 + iTime * 0.4;
    p.xy *= rot(twist);
    
    // --- AUDIO SAMPLING FOR GEOMETRY ---
    // We sample the audio inside the 3D space so different parts of the DNA react differently.
    // 'textureLod' is used inside loops for better performance and stability.
    
    // Bass affects the outer backbones
    float rawBass = textureLod(iChannel0, vec2(0.05, 0.25), 0.0).x + textureLod(iChannel1, vec2(0.05, 0.25), 0.0).x;
    float smoothBass = smoothstep(0.3, 0.9, rawBass); // Softens the pop-in effect
    
    // Mids/Highs affect the specific rungs based on their Z-depth
    // This makes the rungs ripple with the music
    float localFreq = fract(pOrig.z * 0.05 + 0.1); // Assign a frequency based on position
    float rawRung = textureLod(iChannel0, vec2(localFreq, 0.25), 0.0).x + textureLod(iChannel1, vec2(localFreq, 0.25), 0.0).x;
    float smoothRung = smoothstep(0.2, 0.8, rawRung);
    
    // --- THE DOUBLE HELIX BACKBONES ---
    float radius = 1.6;
    float strandThickness = 0.12 + (smoothBass * 0.15); // Strands smoothly pulse thicker
    
    vec2 p1 = vec2(radius, 0.0);
    vec2 p2 = vec2(radius * cos(2.5), radius * sin(2.5)); 
    
    float d1 = length(p.xy - p1) - strandThickness;
    float d2 = length(p.xy - p2) - strandThickness;
    float backbones = min(d1, d2);
    
    // --- THE CONNECTING RUNGS ---
    vec3 q = p;
    float spacing = 0.6;
    q.z = mod(q.z, spacing) - spacing * 0.5;
    
    vec2 center = (p1 + p2) * 0.5;
    vec2 dir = normalize(p2 - p1);
    float len = length(p2 - p1);
    
    vec2 localXY = p.xy - p1;
    float h = clamp(dot(localXY, dir), 0.0, len);
    vec2 perp = localXY - dir * h;
    
    // Rungs grow significantly thicker and smaller based on their specific frequency
    float rungThickness = 0.03 + (smoothRung * 0.18); 
    float rungs = length(vec2(length(perp), q.z)) - rungThickness;
    
    if (backbones < rungs) {
        return vec2(backbones, 1.0);
    }
    return vec2(rungs, 2.0);
}

void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
    vec2 uv = (fragCoord - 0.5 * iResolution.xy) / iResolution.y;

    // --- STABILIZED CAMERA ---
    // The camera glides smoothly forward. Removed audio-speed modifiers to eliminate jerkiness.
    vec3 ro = vec3(0.0, 0.0, iTime * 2.0); 
    vec3 rd = normalize(vec3(uv, 1.0)); 
    
    // --- RAYMARCHING LOOP ---
    float t = 0.0;
    vec3 glow = vec3(0.0);
    
    for(int i = 0; i < 80; i++) {
        vec3 p = ro + rd * t;
        vec2 res = map(p);
        float d = res.x;
        float mat = res.y;
        
        // Dynamic Lighting based on Audio
        float localFreq = fract(p.z * 0.05 + 0.1);
        float rungLight = smoothstep(0.2, 0.9, textureLod(iChannel0, vec2(localFreq, 0.25), 0.0).x + textureLod(iChannel1, vec2(localFreq, 0.25), 0.0).x);
        float bassLight = smoothstep(0.3, 0.9, textureLod(iChannel0, vec2(0.05, 0.25), 0.0).x + textureLod(iChannel1, vec2(0.05, 0.25), 0.0).x);
        
        if (mat == 1.0) {
            // Backbones: Deep glowing blue/purple
            vec3 bbColor = vec3(0.05, 0.1, 0.6) + vec3(0.2, 0.0, 0.8) * bassLight;
            glow += bbColor * (0.015 / (abs(d) + 0.02)); 
        } else {
            // Rungs: Rainbow colors based on depth, flaring up smoothly with the music
            vec3 rungColor = 0.5 + 0.5 * cos(p.z * 1.5 - iTime * 2.0 + vec3(0.0, 2.0, 4.0));
            glow += rungColor * (0.015 / (abs(d) + 0.01)) * (1.0 + rungLight * 3.0);
        }
        
        if(d < 0.001 || t > 40.0) break;
        t += d * 0.7; // Step size safely balanced
    }
    
    // --- FINAL COLOR & FOG ---
    vec3 col = glow * exp(-t * 0.08); // Softer fade into the distance
    
    // Filmic Tone Mapping to preserve color without blinding white spots
    col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);

    fragColor = vec4(col, 1.0);
}
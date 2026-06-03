#ifdef GL_ES
precision highp float;
#endif


// ---- NOISE FUNCTIONS ----
// Standard pseudo-random noise to generate the texture patterns
float noise(in vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f*f*(3.0-2.0*f); // Smoothstep
    float res = mix(mix(fract(sin(dot(i + vec2(0.0,0.0), vec2(12.9898,78.233)))*43758.5453123),
                        fract(sin(dot(i + vec2(1.0,0.0), vec2(12.9898,78.233)))*43758.5453123),f.x),
                    mix(fract(sin(dot(i + vec2(0.0,1.0), vec2(12.9898,78.233)))*43758.5453123),
                        fract(sin(dot(i + vec2(1.0,1.0), vec2(12.9898,78.233)))*43758.5453123),f.x),f.y);
    return res;
}

// Fractal Brownian Motion (Layering noise)
float fbm(in vec2 p) {
    float f = 0.0;
    f += 0.5000*noise(p); p = p*2.02 + vec2(0.15);
    f += 0.2500*noise(p); p = p*2.03 + vec2(0.15);
    f += 0.1250*noise(p); p = p*2.01 + vec2(0.15);
    f += 0.0625*noise(p);
    return f/0.9375;
}

// ---- MAIN SHADER ----
void mainImage( out vec4 fragColor, in vec2 fragCoord ) {
    // Normalize UV coordinates
    vec2 uv = (fragCoord.xy * 2.0 - iResolution.xy) / iResolution.y;
    
    // === AUDIO REACTIVITY ===
    // IMPORTANT: Use texture2D(...) if your environment is WebGL1
    float bass = texture(iChannel0, vec2(0.02, 0.0)).x; // Low frequency
    float mids = texture(iChannel0, vec2(0.3, 0.0)).x;  // Mid frequency
    
    // Sharpen the bass response so it only reacts to loud hits
    float bassActivity = smoothstep(0.3, 0.7, bass) * 1.5; 
    float midActivity = pow(mids, 2.0) * 2.0; // Brightness flash

    // === DOMAIN WARPING ===
    // We use noise to warp the coordinate space of subsequent noise calls.
    vec2 p = uv * 3.0; // Scale space
    
    // Warp Layer 1: Slowly moving background flow
    vec2 q = vec2(fbm(p + iTime * 0.2), 
                  fbm(p + vec2(5.2, 1.3) - iTime * 0.1));
    
    // Warp Layer 2: Highly reactive to BASS audio
    // The 'bassActivity' makes the swirl more turbulent when loud.
    vec2 r = vec2(fbm(p + 4.0*q + vec2(1.7, 9.2) + bassActivity + iTime*0.5),
                  fbm(p + 4.0*q + vec2(8.3, 2.8) - bassActivity + iTime*0.3));
                  
    // Final noise value based on warped coordinates
    float f = fbm(p + 4.0*r);

    // === COLOR GRADING ===
    // Mix deep blue and teal based on the noise pattern
    vec3 col = mix(vec3(0.08, 0.1, 0.3), vec3(0.2, 0.4, 0.8), f);
    
    // Add "Gold" highlights where the warping is strongest
    float highlight = dot(r, r);
    col = mix(col, vec3(0.9, 0.7, 0.3), highlight * highlight * 0.8);
    
    // Audio Brightness Flash (reactive to Mids/Voice)
    col *= (0.8 + midActivity * 1.2);
    
    // Contrast and Vignette for depth
    col = col * col * 3.8; // Increase contrast
    col *= 1.0 - length(uv) * 0.4; // Darken edges

    fragColor = vec4(col, 1.0);
}


// Audio-Reactive Dot Matrix Sphere - SMOOTH MOVEMENT
// IMPORTANT: Set iChannel0 to Microphone (Misc -> Microphone)

// --- MATH & UTILS ---
mat2 rot(float a) {
    float s = sin(a), c = cos(a);
    return mat2(c, -s, s, c);
}

// 3D Random Hash Function
vec3 hash33(vec3 p3) {
    p3 = fract(p3 * vec3(.1031, .1030, .0973));
    p3 += dot(p3, p3.yxz+33.33);
    return fract((p3.xxy + p3.yxx)*p3.zyx);
}

// Palette
vec3 getPalette(float t) {
    vec3 a = vec3(0.5, 0.5, 0.5);
    vec3 b = vec3(0.5, 0.5, 0.5);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.263, 0.416, 0.557);
    return a + b * cos(6.28318 * (c * t + d));
}

void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
    // 1. Setup
    vec2 uv = (fragCoord - 0.5 * iResolution.xy) / iResolution.y;
    
    // --- 2. AUDIO INPUT ---
    
    // A. SNAPPY AUDIO (For Dots)
    // We grab the specific bass frequency for the dots
    float rawVol = texture(iChannel0, vec2(0.05, 0.0)).x;
    float threshold = 0.15;
    float inputVal = max(0.0, rawVol - threshold) / (1.0 - threshold);
    
    // Exponential Curve (Snappy/Fast for dots)
    float dotAudio = pow(inputVal, 2.0); 
    dotAudio *= 1.5; 
    dotAudio = clamp(dotAudio, 0.0, 1.0);

    // B. SMOOTH AUDIO (For Size/Movement)
    // [FIX 1] We average 3 bass frequencies to reduce "jitter/flash"
    float smoothVol = texture(iChannel0, vec2(0.02, 0.0)).x + 
                      texture(iChannel0, vec2(0.05, 0.0)).x + 
                      texture(iChannel0, vec2(0.10, 0.0)).x;
    smoothVol /= 3.0; // Average them
    
    // [FIX 2] Use linear response (no pow) so it expands gently
    float radiusAudio = max(0.0, smoothVol - threshold) / (1.0 - threshold);
    
    // 3. Ray-Sphere Intersection
    vec3 ro = vec3(0.0, 0.0, -2.2); 
    vec3 rd = normalize(vec3(uv, 1.0)); 
    
    // [FIX 3] Smoother Expansion
    // Reduced multiplier to 0.12 so it doesn't jump as aggressively
    float radius = 0.55 + (radiusAudio * 0.12);
    
    float t = dot(ro, rd) * dot(ro, rd) - (dot(ro, ro) - radius * radius);
    
    vec3 col = vec3(0.0);
    
    if (t > 0.0) {
        float d = -dot(ro, rd) - sqrt(t);
        vec3 pOnSphere = ro + rd * d;
        
        vec3 pRotated = pOnSphere;
        pRotated.xz *= rot(iTime * 0.2);
        pRotated.xy *= rot(iTime * 0.1);
        
        // --- 4. 3D CELLULAR GRID ---
        
        float density = 30.0;
        
        vec3 pScaled = pRotated * density;
        vec3 id = floor(pScaled);
        vec3 local = fract(pScaled);
        
        float minDist = 100.0;
        vec3 closestCellId = vec3(0.0);
        
        // Search 3x3x3 neighbors
        for(int z=-1; z<=1; z++) {
            for(int y=-1; y<=1; y++) {
                for(int x=-1; x<=1; x++) {
                    vec3 offset = vec3(float(x), float(y), float(z));
                    vec3 currentId = id + offset;
                    vec3 r = hash33(currentId); 
                    vec3 pointPos = offset + r - local;
                    float dist = length(pointPos);
                    
                    if(dist < minDist) {
                        minDist = dist;
                        closestCellId = currentId;
                    }
                }
            }
        }
        
        float rnd = hash33(closestCellId).x;
        
        // --- 5. VISIBILITY & COLOR ---
        // Use the 'dotAudio' (Snappy) here so lights still flicker to the beat
        float visibility = 0.0;
        if (dotAudio > rnd) {
            visibility = smoothstep(rnd, rnd + 0.15, dotAudio);
        }
        if (dotAudio < 0.01) visibility = 0.0;
        
        if (visibility > 0.01) {
            float dotSize = 0.4 * visibility; 
            float mask = smoothstep(dotSize, dotSize - 0.1, minDist);
            
            vec3 baseColor = getPalette(length(closestCellId) * 0.05 + iTime * 0.5);
            baseColor *= 3.0; 
            
            vec3 glint = vec3(1.0) * smoothstep(0.0, 0.01, minDist) * 0.01;
            
            vec3 finalDotColor = baseColor + glint;
            
            col = finalDotColor * mask * visibility;
            
            // Shading
            vec3 normal = normalize(pOnSphere);
            float shade = max(0.0, dot(normal, vec3(0.0, 0.0, -1.0)));
            col *= 0.2 + 0.8 * shade;
        }
    }
    
    col = pow(col, vec3(0.4545));
    fragColor = vec4(col, 1.0);
}
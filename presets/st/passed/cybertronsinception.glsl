// --- CYBER-CATHEDRAL: THE SWEET SPOT ---
// BALANCED: High Aesthetic // Optimized Math

#define MAX_STEPS 80        // Smooth enough, but not wasteful
#define SURF_DIST 0.01      // Standard precision
#define MAX_DIST 40.0       // Render distance
#define STEP_FACTOR 0.8     // Marching speed

// --- UTILS ---

mat2 rot(float a) {
    float s = sin(a), c = cos(a);
    return mat2(c, -s, s, c);
}

// 1. Box Primitive
float sdBox(vec3 p, vec3 b) {
    vec3 q = abs(p) - b;
    return length(max(q, 0.0)) + min(max(q.x, max(q.y, q.z)), 0.0);
}

// 2. Octahedron (The Crystal)
float sdOctahedron(vec3 p, float s) {
    p = abs(p);
    return (p.x + p.y + p.z - s) * 0.57735027;
}

// --- THE MAP ---

vec2 map(vec3 p) {
    float t = iTime;
    
    // Glitch Domain Warp (The "Wobble")
    // Optimization: only apply on the X axis using a simple sin
    if(p.y > 0.0) p.x += sin(p.y * 10.0 + t * 5.0) * 0.02;

    // 1. THE FLOOR (Infinite Grid)
    // Uses simple Trig for height (Fast) instead of Noise (Slow)
    vec3 pF = p;
    vec2 id = floor(pF.xz / 2.0);
    pF.xz = mod(pF.xz, 2.0) - 1.0;
    
    // The "Wave" height
    float h = sin(id.x * 0.5 + t) * cos(id.y * 0.5 + t * 0.8) * 1.5;
    h = floor(h * 2.0) * 0.5; // 32-bit quantization
    
    float dFloor = sdBox(pF - vec3(0, -3.0 + h * 0.8, 0), vec3(0.95, 1.0, 0.95));

    // 2. THE ARTIFACT
    vec3 pArt = p - vec3(0.0, 1.0 + sin(t)*0.3, 0.0);
    pArt.xy *= rot(t * 0.5);
    pArt.xz *= rot(t * 0.8);
    
    float dArt = sdOctahedron(pArt, 1.2);
    // Cutout
    dArt = max(dArt, -sdBox(pArt, vec3(2.0, 0.2, 0.2))); 

    // Union
    float d = min(dFloor, dArt);
    float mat = (dFloor < dArt) ? 1.0 : 2.0;

    return vec2(d, mat);
}

// --- RENDERER ---

vec3 getNormal(vec3 p) {
    float d = map(p).x;
    vec2 e = vec2(0.01, 0.0);
    return normalize(vec3(
        d - map(p - e.xyy).x,
        d - map(p - e.yxy).x,
        d - map(p - e.yyx).x
    ));
}

void mainImage( out vec4 fragColor, in vec2 fragCoord ) {
    vec2 uv = (fragCoord - 0.5 * iResolution.xy) / iResolution.y;
    
    // Camera
    float t = iTime;
    vec3 ro = vec3(5.0 * sin(t * 0.2), 3.0 + cos(t*0.3), 5.0 * cos(t * 0.2));
    vec3 ta = vec3(0, 0.5, 0);
    
    vec3 fwd = normalize(ta - ro);
    vec3 right = normalize(cross(vec3(0, 1, 0), fwd));
    vec3 up = cross(fwd, right);
    vec3 rd = normalize(fwd + right * uv.x + up * uv.y);

    // --- RAYMARCHING ---
    float d = 0.0;
    float dist = 0.0;
    float mat = 0.0;
    float glow = 0.0;
    
    for(int i=0; i<MAX_STEPS; i++) {
        vec3 p = ro + rd * dist;
        vec2 res = map(p);
        d = res.x;
        mat = res.y;
        
        // CONDITIONAL GLOW:
        // Only calculate glow math if we are somewhat close to surface
        if(d < 0.6) {
            glow += 0.005 * (1.0 / (d + 0.01));
        }
        
        if(d < SURF_DIST || dist > MAX_DIST) break;
        dist += d * STEP_FACTOR;
    }

    // --- SHADING ---
    vec3 col = vec3(0.0);
    vec3 bg = vec3(0.1, 0.05, 0.2) * (1.0 - length(uv) * 0.8); // Purple gradient background
    
    if(dist < MAX_DIST) {
        vec3 p = ro + rd * dist;
        vec3 n = getNormal(p);
        vec3 r = reflect(rd, n);
        
        // Lighting
        float dif = dot(n, normalize(vec3(1, 2, -1))) * 0.5 + 0.5;
        float fre = pow(1.0 + dot(rd, n), 3.0); // Rim light (Essential for "Extra" look)
        
        if(mat < 1.5) {
            // FLOOR: Neon Grid
            // Logic: Dark blocks, Bright edges
            vec2 grid = fract(p.xz * 1.0) - 0.5;
            float line = step(0.46, max(abs(grid.x), abs(grid.y)));
            
            vec3 base = vec3(0.02, 0.0, 0.05); // Deep purple base
            vec3 neon = vec3(1.0, 0.0, 0.8);   // Hot pink lines
            
            col = mix(base, neon * 2.0, line); // *2.0 for HDR emission
            col += fre * vec3(0.0, 0.5, 1.0);  // Cyan reflection on floor
        } else {
            // ARTIFACT: Chrome Vaporwave
            // Fake Environment Map: simply mapping the reflection vector to cosine colors
            vec3 refCol = 0.5 + 0.5 * cos(r.y * 5.0 + vec3(0, 2, 4) + t);
            
            col = vec3(0.1) + refCol * 1.5; // Base chrome
            col += fre * vec3(1.0) * 2.0;   // White hot edges
        }
        
        // Fog (Distance Fade)
        col = mix(col, bg, smoothstep(5.0, 30.0, dist));
    } else {
        col = bg;
        // Retro Sun / Grid in Sky
        float skyLine = step(0.99, sin(uv.y * 60.0 - t * 2.0)); // Scrolling lines
        col += skyLine * vec3(0.5, 0.0, 0.3) * 0.5;
    }
    
    // --- POST FX ---
    
    // 1. Apply the accumulated Glow (The "Dreamy" look)
    col += glow * vec3(0.4, 0.2, 1.0) * 0.05;
    
    // 2. Chromatic Aberration (Cheap)
    // Offset red/blue channels based on distance from center
    float offset = length(uv) * 0.015;
    col.r += offset; 
    col.b -= offset;
    
    // 3. Scanlines
    col *= 0.9 + 0.1 * sin(fragCoord.y * 0.7);
    
    // 4. Color Bit-Crushing (The 32-bit aesthetic)
    // Reduce color palette to 32 shades per channel
    col = floor(col * 32.0) / 32.0;
    
    // 5. Vignette
    col *= 1.0 - dot(uv, uv) * 0.6;

    fragColor = vec4(col, 1.0);
}

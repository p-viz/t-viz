vec3 trianglePalette(float t) {
    vec3 a = vec3(0.5, 0.5, 0.5);
    vec3 b = vec3(0.5, 0.5, 0.5);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.663, 0.110, 0.671); 
    return a + b * cos(6.283185 * (c * t + d));
}

mat2 rotate(float angle) {
    float s = sin(angle); float c = cos(angle);
    return mat2(c, -s, s, c);
}

float sdEquilateralTriangle(in vec2 p, in float r) {
    const float k = sqrt(3.0);
    p.x = abs(p.x) - r;
    p.y = p.y + r/k;
    if(p.x + k*p.y > 0.0) p = vec2(p.x - k*p.y, -k*p.x - p.y) / 2.0;
    p.x -= clamp(p.x, -2.0*r, 0.0);
    return -length(p) * sign(p.y);
}

// Helper function to render the entire scene for a specific UV
// This allows us to sample the scene multiple times for the RGB split
vec3 renderScene(vec2 uv, float bass, float mid, float treble) {
    vec3 color = vec3(0.0);
    vec2 uv0 = uv;
    
    // Mask Logic (Lowered)
    vec2 maskUV = uv;
    maskUV.y += 0.2; 
    float maskDist = sdEquilateralTriangle(maskUV, 0.6 + (bass * 0.1));
    float mask = smoothstep(-0.01, 0.01, maskDist);

    // Warp Starfield
    float angle = atan(uv0.y, uv0.x);
    float dist = length(uv0);
    float starSpeed = iTime * (1.0 + bass * 0.5) + (treble * 0.2); 
    float starTrail = sin(angle * 100.0) * sin(dist * 10.0 - starSpeed);
    starTrail = smoothstep(0.9, 1.0, starTrail); 
    vec3 starColor = vec3(0.2, 0.1, 0.4) * starTrail * dist * (0.5 + treble * 1.5);
    color += starColor * mask;

    // Fractal Delta
    vec2 fUV = uv;
    
// --- NEW DISTORTION LOGIC ---
    // Delay variables
    float delayStart = 1200.0; // Start fading in at 15 minutes
    float delayEnd = 2400.0;   // Fully visible by 17 minutes
    
    // Creates a multiplier that is 0.0 before 10s, and smoothly ramps to 1.0 by 12s
    float activation = smoothstep(delayStart, delayEnd, iTime); 

    // Multiply the final distortion by the activation value
    float distortion = sin(uv.y * 5.0 + iTime * 80.0) * ((bass - mid - treble) * 0.35);
    fUV.x += distortion * activation; 
    // ----------------------------

    for (float i = 0.0; i < 4.0; i++) {
        fUV = abs(fUV) - (0.45 + bass * 0.05);
        fUV *= rotate(iTime * 0.2 + i * 0.5 + (treble * 0.3));
        
        float d = sdEquilateralTriangle(fUV, 0.35);
        
        // Glow and color logic
        float glow = pow((0.0025 + mid * 0.005 + iTime * .00001 ) / abs(d), 1.75 - (treble * 0.2));
        vec3 col = trianglePalette(i * 0.15 + iTime * 0.1);
        color += (col * glow * (1.0 + bass)) * mask;
    }
    
    // Rim Glow
    color += trianglePalette(iTime * 0.1) * (0.025 / abs(maskDist)) * mask;
    
    return color;
}
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = (fragCoord * 2.0 - iResolution.xy) / iResolution.y;
    
    float bass = texture(iChannel0, vec2(0.05, 0.25)).x;
    float mid = texture(iChannel0, vec2(0.4, 0.25)).x;
    float treble = texture(iChannel0, vec2(0.8, 0.25)).x;

    // --- CHROMATIC ABERRATION ---
    // Only triggers when Bass and Treble are both high (The "Peak")
    float peakEnergy = pow(bass * treble, 2.0) * 0.05; 
    
    // Sample the scene three times (Red, Green, Blue) with slightly different UVs
    float r = renderScene(uv + vec2(peakEnergy, bass * iTime * -0.000075), bass, mid, treble).r;
    float g = renderScene(uv, bass, mid, treble).g;
    float b = renderScene(uv - vec2(peakEnergy, mid * iTime * 0.00004), bass, mid, treble).b;
    
    vec3 finalColor = vec3(r, g, b);

    // Final Polish
    finalColor *= smoothstep(2.0, 0.7, length(uv)); // Soft Vignette
    finalColor *= (1.0 + bass * 0.25);              // Global Bass Pulse
    
    fragColor = vec4(finalColor, 1.0);
}
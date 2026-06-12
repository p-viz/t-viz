// cosine based palette, 4 vec3 params
// from https://iquilezles.org/articles/palettes/
vec3 palette( in float t, in vec3 a, in vec3 b, in vec3 c, in vec3 d )
{
    return a + b*cos( 6.283185*(c*t+d) );
}
vec3 rainbow(in float t) {
    return palette(t, vec3(0.5), vec3(0.5), vec3(1.0), vec3(0.00, 0.33, 0.67));
}

// Official HSV to RGB conversion 
// from https://www.shadertoy.com/view/MsS3Wc
vec3 hsv2rgb( in vec3 c )
{
    vec3 rgb = clamp( abs(mod(c.x*6.0+vec3(0.0,4.0,2.0),6.0)-3.0)-1.0, 0.0, 1.0 );

	rgb = rgb*rgb*(3.0-2.0*rgb); // cubic smoothing	

	return c.z * mix( vec3(1.0), rgb, c.y);
}

// Finding the current pitch within the human range (WIP)
vec2 findPeakFreq() {
    // Parameters
    const int steps = 100;
    const float fmin = 0.01, fmax = 0.20;
    const float a = log(fmax / fmin) / float(steps), b = log(fmin);
    
    float peakFreq = 0.0;
    float peakVolume = 0.0;
    for (int i = 0; i < steps; ++i) {  // log scale
        float x = exp(a * float(i) + b);
        float y = texture(iChannel0, vec2(x, 0.25)).x;
        if (y > peakVolume) {
            peakVolume = y;
            peakFreq = float(i) / float(steps);
        }
    }
    return vec2(peakFreq, peakVolume);
}

#define MODE 3  // 1 - single neon, 2 - multi neon, 3 - floating mandalas, 0 - gaussian

void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
    // Constants
    const float noiseLevel = 0.3;

    // create pixel coordinates
	vec2 uv = (2. * fragCoord.xy - iResolution.xy) / iResolution.yy;  // [-a, a] x [1, 1]
    float aspect = iResolution.x / iResolution.y;
    float r = distance(uv, vec2(0, 0));
    
    vec2 freqVol = findPeakFreq();  // uniform
    
    //vec3 col = pow(vec3(1)*exp(-(r-0.8)*(r-0.8)/0.001), vec3(0.773,0.153,0.086));
    //vec3 col = vec3(0.090,0.278,0.851) * 0.1 / abs(r-0.8);  // neon light effect
    
    //float note = freqVol.x;  // extract the human voice region to [0, 1)
    //float amplitude = 0.5 * smoothstep(noiseLevel, 1.0, freqVol.y);
    
    float hue = freqVol.x; // iMouse.x / iResolution.x;
    float sat = 1.0;
    float val = smoothstep(noiseLevel, 1.0, freqVol.y); // 0.03;
    #if MODE == 1
        vec3 col = 0.2 * hsv2rgb(vec3(hue, sat, val)) / (abs(r-0.6) + 0.01);
    #elif MODE == 2
        vec3 col = 0.2 * hsv2rgb(vec3(hue, sat, val)) / (abs(sin(10.0*freqVol.y*(r-0.3))) + 0.01);
    #elif MODE == 3
        // Inspired from https://www.tandfonline.com/doi/full/10.1080/17513472.2025.2457917#graphical-abstract
        vec3 col = hsv2rgb(vec3(hue, sat, val)) * cos(exp(2.0*freqVol.y) / (r + 1e-1));
    #else
        vec3 col = 4.0*hsv2rgb(vec3(hue, sat, val))*exp(-(r-0.6)*(r-0.6)/0.003);
        //vec3 col = pow(vec3(1)*exp(-(r-0.6)*(r-0.6)/0.01), hsv2rgb(vec3(hue, sat, val)));
    #endif
    
    fragColor = vec4(col,1.0);
    //fragColor = vec4(hsv2rgb(vec3(fragCoord.x / iResolution.x, 1.0, 1.0)),1.0);
    
    
    if (false) {  // wave demo
        // From
        // first texture row is frequency data
        float fft  = textureLod( iChannel0, vec2(uv.x,0.25), 0.0 ).x; 

        // second texture row is the sound wave
        float wave = textureLod( iChannel0, vec2(uv.x,0.75), 0.0 ).x;

        // convert frequency to colors
        //vec3 col = vec3(1.0)*fft;
        vec3 col = vec3(0.0);

        // add wave form on top	
        col += exp(-(uv.y-wave)*(uv.y-wave)/0.0001);

        col = pow( col, vec3(0.773,0.153,0.086) );

        // output final color
        fragColor = vec4(col,1.0);
    }
}
// Use a more precise definition of PI for mathematical operations
const float PI = 3.141592653589793;
const float FREQ_RANGE = 64.0; // or another appropriate value

#define RADIUS 0.6
#define BRIGHTNESS 0.2
#define SPEED 0.5


// Convert HSV to RGB: Ensuring const correctness and vec3 for p
vec3 hsv2rgb(const vec3 c) {
    const vec4 K = vec4(1.0, 2.0 / 3.0, 1.0 / 3.0, 3.0);
    vec3 p = abs(fract(c.xxx + K.xyz) * 6.0 - K.www);
    return c.z * mix(K.xxx, clamp(p - K.xxx, 0.0, 1.0), c.y);
}


vec3 gradientColor(float t) {
    vec3 a = vec3(0.5, 0.5, 0.5);
    vec3 b = vec3(0.5, 0.5, 0.5);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.0, 0.33, 0.67); // these control the range of colors
    return a + b * cos(2.0 * PI * (c * t + d));
}

// Improved luminance calculation with const quality for weights
float luminance(const vec3 color) {
  const vec3 lumWeight = vec3(0.299, 0.587, 0.114);
  return dot(color, lumWeight);
}


// Enhanced frequency retrieval with smooth interpolation between index frequencies
float getFrequency(float x) {
	float baseIndex = floor(x * FREQ_RANGE) / FREQ_RANGE;
	float sum = 0.0;
	float count = 0.0;


	// Smoothing by averaging over a range of indices
	for(float i = -2.0; i <= 2.0; i += 1.0){
		sum += texture(iChannel0, vec2(baseIndex + i / FREQ_RANGE, 0.25)).x;
		count += 1.0;
	}


	return (sum / count) + 0.06;
}


// Blending frequencies for smoother visual transitions
float blendFrequencies(const float x) {
    float blended = smoothstep(0.0, 1.0, fract(x * FREQ_RANGE));


    float freq1 = getFrequency(floor(x * FREQ_RANGE) / FREQ_RANGE);
    float freq2 = getFrequency(floor(x * FREQ_RANGE + 1.0) / FREQ_RANGE);


    return mix(freq1, freq2, blended);
}


// Rendering the halo effect
vec3 renderHalo(const vec2 fragment, const float radius) {
    float dist = length(fragment);
    float ring = 1.0 / abs(dist - radius);
    float brightness = dist < radius ? BRIGHTNESS * 0.3 : BRIGHTNESS;
    vec3 col = vec3(0.0);


    float angle = atan(fragment.x, fragment.y);
    vec3 hsvColor = vec3((angle + iTime * 0.25) / (PI * 2.0), 1.0, 1.0);
    col += hsv2rgb(hsvColor) * ring * brightness;

    float frequency = max(blendFrequencies(abs(angle / PI)) - 0.02, 0.0);
    col *= frequency;
    col *= smoothstep(radius * 0.5, radius, dist);
    
    float t = iTime * 0.1 + (angle + 0.5) / (PI * 2.0); // Adjust time influence
    col += gradientColor(t) * ring * (brightness * 0.2); // Use the gradient function

    return col;
}

// Generating the line visual based on frequency
vec3 renderLine(const vec2 fragment, const float radius, const float x) {
    vec3 col = hsv2rgb(vec3(x * 0.23 + iTime * 0.12, 1.0, 1.0));
    float freq = abs(fragment.x * 0.5);
    col *= (1.0 / abs(fragment.y)) * BRIGHTNESS * getFrequency(freq);  
    col *= smoothstep(radius, radius * 1.8, abs(fragment.x));
    return col;
}


// Main image function to render the visuals
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 fragPos = (fragCoord / iResolution.xy - 0.5) * 2.0;
    fragPos.x *= iResolution.x / iResolution.y;


    vec3 color = vec3(0.0134, 0.052, 0.1);
    color += renderHalo(fragPos, RADIUS);


    // Rotating the position for dynamic effects
    float c = cos(iTime * SPEED);
    float s = sin(iTime * SPEED);
    vec2 rot = mat2(c, s, -s, c) * fragPos;
    color += renderLine(rot, RADIUS, rot.x);


    color += max(luminance(color) - 1.0, 0.0);


    fragColor = vec4(color, 1.0);
}
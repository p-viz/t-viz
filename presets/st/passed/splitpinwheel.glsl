#define MAX_STEPS 60
#define MAX_DIST 100.0
#define SURF_DIST 0.01
#define NUM_RECTANGLES 20
#define PI 3.14159265359


float getLowFreq() {
    return texture(iChannel0, vec2(0.1, 0.0)).x;
}

float getMidFreq() {
    return texture(iChannel0, vec2(0.5, 0.0)).x;
}

float getHighFreq() {
    return texture(iChannel0, vec2(0.9, 0.0)).x;
}

float getAudioIntensity() {
    return (getLowFreq() + getMidFreq() + getHighFreq()) / 3.0;
}

vec3 palette(float t, vec3 a, vec3 b, vec3 c, vec3 d) {
    return a + b * cos(6.28318 * (c * t + d));
}

float hash(float n) {
    return fract(sin(n) * 43758.5453);
}

float sdBox(vec3 p, vec3 b) {
    vec3 q = abs(p) - b;
    return length(max(q, 0.0)) + min(max(q.x, max(q.y, q.z)), 0.0);
}

float map(vec3 p, out int id) {
    float tunnel = -length(p.xy) + 3.0 + sin(p.z * 0.2 + iTime) * 0.1;
    
    float audioIntensity = getAudioIntensity();
    float boxWidth = 0.8 + audioIntensity * 0.2;
    float boxHeight = 1.2 + audioIntensity * 0.3;
    float boxDepth = 0.1 + getHighFreq() * 0.1;
    float boxSpacing = 2.5 - audioIntensity * 0.5;
    
    float boxes = MAX_DIST;
    id = -1;
    
    float zSection = floor(p.z / boxSpacing);
    for (int i = 0; i < 8; i++) {
        float zi = zSection + float(i);
        float zOffset = mod(p.z - zi * boxSpacing, -10.0) - 2.0;
        float xOffset = sin(zi * 0.1 + iTime * 0.5) * 1.5;
        float yOffset = cos(zi * 0.1 + iTime * 0.5) * 1.5;
        vec3 q = vec3(p.x - xOffset, p.y - yOffset, zOffset);
        float box = sdBox(q, vec3(boxWidth, boxHeight, boxDepth));
        if (box < boxes) {
            boxes = box;
            id = int(zi);
        }
    }
    
    return max(tunnel, -boxes);
}

float rayMarch(vec3 ro, vec3 rd, out int id) {
    float dO = 0.0;
    id = -10;
    
    for(int i = 0; i < MAX_STEPS; i++) {
        vec3 p = ro + rd * dO;
        int tempId;
        float dS = map(p, tempId);
        if (tempId != -1) id = tempId;
        dO += dS;
        if(dO > MAX_DIST || abs(dS) < SURF_DIST) break;
    }
    
    return dO;
}

vec3 getNormal(vec3 p) {
    int id;
    vec2 e = vec2(0.01, 0);
    return normalize(vec3(
        map(p + e.xyy, id) - map(p - e.xyy, id),
        map(p + e.yxy, id) - map(p - e.yxy, id),
        map(p + e.yyx, id) - map(p - e.yyx, id)
    ));
}

void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = (fragCoord - 0.5 * iResolution.xy) / iResolution.y;
    
    // Adjust camera position and field of view
    float fov = radians(180.0); // 180-degree field of view
    vec3 ro = vec3(0, 0, iTime * 10.0 - 3.0); // Move camera back slightly
    vec3 rd = normalize(vec3(sin(fov/2.0)*uv.x, sin(fov/2.0)*uv.y, -cos(fov/2.0)));
    
    // Rotate the ray direction to look forward
    float cosTheta = cos(PI/2.0);
    float sinTheta = sin(PI/2.0);
    rd = vec3(rd.x, cosTheta * rd.y + sinTheta * rd.z, -sinTheta * rd.y + cosTheta * rd.z);
    
    int id;
    float d = rayMarch(ro, rd, id);
    vec3 p = ro + rd * d;
    
    vec3 n = getNormal(p);
    
    vec3 a = vec3(0.784,0.000,1.000);
    vec3 b = vec3(1.000,1.000,1.000);
    vec3 c = vec3(0.114,0.325,0.604);
    vec3 d_color = vec3(0.000,0.482,1.000);
    
    float t = iTime * 0.1 + getAudioIntensity() * 0.5;
    vec3 baseColor = palette(t + p.z * 0.05, a, b, c, d_color);
    
    if (id != -1) {
        float rectT = t + float(id) * 0.1 + hash(float(id)) * 10.0;
        baseColor = palette(rectT, a, b, c, d_color);
    }
    
    vec3 l = normalize(vec3(0.0, 0.0, -1.0));
    float dif = clamp(dot(n, l), 0., 1.);
    float amb = 0.5 + 0.5 * n.y;
    
    float fresnel = pow(1.0 + dot(rd, n), 5.0);
    
    vec3 color = baseColor * (dif * 0.1 + amb * 0.1) + fresnel * vec3(0.2, 0.4, 0.6);
    
    color = mix(color, vec3(0.0), 1.0 - exp(-0.01 * d * d));
    
    color *= 10.3 + getAudioIntensity() * 0.5;
    
    // Add a circular mask
    float radius = length(uv);
    float circleMask = smoothstep(0.2, 1.0, radius);
    color = mix(color, vec3(0.0), circleMask);
    
    fragColor = vec4(color, 1.0);
}
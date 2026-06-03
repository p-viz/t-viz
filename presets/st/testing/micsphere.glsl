#define PI 3.14159265

vec3 palette(in float t) {
    vec3 a = vec3(0.5, 0.5, 0.5);
    vec3 b = vec3(0.5, 0.5, 0.5);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.2, 0.4, 0.5);
    return a + b * cos(2.0 * PI * (c * t + d));
}

void mainImage(out vec4 color, in vec2 coord) {
    vec2 uv = (2.0 * coord - iResolution.xy) / iResolution.y;

    float angle = atan(-uv.y, -uv.x) / (2.0 * PI);
    float dist = length(uv) * 1.5;

    float level = pow(texture(iChannel1, vec2(0.0, angle)).x, 0.5);

    angle = abs(2.0 * (1.0 - angle));

    if (dist < 1.0) {
        dist = pow(dist, (1.0 - 0.95 * level) * 20.0);
    } else {
        float falloff = 1.01;
        dist = pow(pow(2.0, 100.0), 1.0 - dist);
    }

    vec3 result = (1.0 + 5.0 * level) * dist * palette(-iTime / 2.0 + angle);
    color = tanh(vec4(result, 1.0));
}
// Day 30!
// I have not ever tried to do something that is audio - reactive,
// so I thought that I might as well.

# define res iResolution.xy
# define PI 3.1415926535897932384626433

// Iq's palette.
// ( shadertoy.com/view/ll2GD3 )
vec3 pal( in float t, in vec3 a, in vec3 b, in vec3 c, in vec3 d )
{
    return a + b*cos( 6.28318*(c*t+d) );
}

float sdCircle(vec2 p, vec2 c, float r) {
    return length(p - c) - r;
}

// Taken from iq's many SDFS.
// ( iquilezles.org/articles/distfunctions2d )
float sdOrientedBox( in vec2 p, in vec2 a, in vec2 b, float th )
{
    float l = length(b-a);
    vec2  d = (b-a)/l;
    vec2  q = (p-(a+b)*0.5);
          q = mat2(d.x,-d.y,d.y,d.x)*q;
          q = abs(q)-vec2(l,th)*0.5;
    return length(max(q,0.0)) + min(max(q.x,q.y),0.0);    
}

float sdScene(vec2 p, vec4 bucket) {
    // Calculate polar coordinates for the point.
    float r = length(p);
    float angle = atan(p.y, p.x);
    
    // Add on the radius and part of the sound
    // to add the curling effect.
    angle += r * 3.0 + bucket.x * 0.2;
    
    float M = 2.0 * PI / 36.0;
    angle = mod(angle, M) - M * 0.5;
    
    // Go back to cartesian coordiantes.
    vec2 newP = vec2(cos(angle) * r, sin(angle) * r);
    
    // Take the distance to the box.
    float d = sdOrientedBox(newP, vec2(0.0, 0.0), vec2(0.6, 0.0), r * r * 0.1);
    
    // Circle in the center, two rings on the outside.
    float d2 = sdCircle(p, vec2(0.0, 0.0), 0.1);
    float d3 = abs(d2) - 0.005;
    float d4 = abs(sdCircle(p, vec2(0.0, 0.0), 0.6)) - 0.005;
    
    // Subtract the circle from the center, add on the two rings.
    return min(min(max(d, -d2), d3), d4);
}

void mainImage( out vec4 O, in vec2 I )
{
    vec2 p = 1.3 * (I - 0.5 * res) / res.y;
    
    // Get the information as a circle.
    float angle = atan(p.y, p.x);
    float radius = length(p);
    
    angle *= 2.0 * 3.141 / 512.0;
    
    vec2 bPos = vec2(cos(angle) * radius, sin(angle) * radius);
    
    vec4 bucket = texture(iChannel0, bPos);
    
    // Coloring.
    float dist = sdScene(p, bucket);
    
    vec3 col = vec3(0.0, 0.0, 0.1);
    
    float t = 1.0 - smoothstep(0.0, 3.0 / res.y, dist);
    
    vec3 a = vec3(0.5, 0.5, 0.5);
    vec3 b = vec3(0.5, 0.5, 0.5);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.0, 0.1, 0.2);
    vec3 color = 0.7 * pal( length(p) + bucket.x * 0.5 + iTime * 0.1, a, b, c, d );
    
    col = mix(col, color, t);
    
    O = vec4(col, 1.0);
}
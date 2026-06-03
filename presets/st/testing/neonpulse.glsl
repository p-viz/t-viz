// Heavily inspired by all work from QuantumSuper
// https://www.shadertoy.com/user/QuantumSuper

#define PI 3.14159265359
#define TAU 6.28318530718

vec4 fft, ffts;

// based on compresfft from QuantumSuper
// https://www.shadertoy.com/user/QuantumSuper
void compressFft(){
    fft = vec4(0); ffts = vec4(0);
    for (int n=0;n<3;n++) fft.x += texelFetch(iChannel0, ivec2(n,0),0).x;
    for (int n=6;n<8;n++) ffts.x += texelFetch(iChannel0, ivec2(n,0),0).x;
    for (int n=8;n<14;n+=2) ffts.y += texelFetch(iChannel0, ivec2(n,0),0).x;
    for (int n=14;n<24;n+=4) ffts.z += texelFetch(iChannel0, ivec2(n,0),0).x;
    for (int n=24;n<95;n+=10) fft.z += texelFetch(iChannel0, ivec2(n,0),0).x;
    for (int n=95;n<512;n+=100) fft.w += texelFetch(iChannel0, ivec2(n,0),0).x;

    fft.y = ffts.x+ffts.y+ffts.z;
    ffts.w = dot(fft,vec4(1));
    fft /= vec4(3,8,8,5);
    ffts /= vec4(2,3,3,23);
}

float glow(float d, float w){ return clamp(w/max(w,d),0.,1.); }
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float hash21(vec2 p){ p=fract(p*vec2(13.81,741.76)); p+=dot(p,p+42.23); return fract(p.x*p.y); }

float sdCircle(vec2 p, float r){ return length(p)-r; }

float sdBox(vec2 p, vec2 b){
    vec2 d = abs(p)-b;
    return length(max(d,0.0))+min(max(d.x,d.y),0.0);
}

float sdTri(vec2 p){
    const float k = 1.732;
    p.x = abs(p.x)-1.0;
    p.y = p.y+1.0/k;
    if(p.x+k*p.y>0.0) p=vec2(p.x-k*p.y,-k*p.x-p.y)/2.0;
    p.x -= clamp(p.x,-2.0,0.0);
    return -length(p)*sign(p.y);
}

vec3 palette(float t){
    return 0.5 + 0.5*cos(TAU*(t+vec3(0.0,0.33,0.67)));
}

float shatter(vec2 p){
    vec2 id = floor(p);
    float h = hash21(id)*ffts.w; // just added *ffts.w
    vec2 fp = fract(p)-0.5;
    float d = length(fp*(0.6+0.4*sin(h+iTime))) - 0.25;
    return smoothstep(0.02,0.0,abs(d)) * (0.3+0.7*h);
}

void mainImage(out vec4 fragColor, in vec2 fragCoord)
{
    compressFft();

    vec2 uv = (2.*fragCoord - iResolution.xy) / max(iResolution.x,iResolution.y);
    float bass = fft.x;
    float mid  = fft.y;
    float high = fft.z;

    float t = iTime*0.25;

    // Kaleidoscope symmetry
    float a = atan(uv.y,uv.x);
    float r = length(uv);
    float k = 6.0 + floor(mid*6.0);
    a = mod(a, TAU/k) - TAU/(2.0*k);
    uv = vec2(cos(a),sin(a))*r;

    // Shape morph: circle ⇄ triangle ⇄ box
    vec2 p = uv * rot(t*0.3);
    float dC = sdCircle(p, 0.22+0.05*bass);
    float dT = sdTri(p*3.0)/(3.0);
    float dB = sdBox(p, vec2(0.20+0.04*mid));

    float m1 = smoothstep(0.2,0.8,mid);
    float m2 = smoothstep(0.3,0.9,high);
    float d = mix(dC,dT,m1);
    d = mix(d,dB,m2);

    float core = glow(abs(d),0.01)*(0.7+bass*1.8);

    // Mandala ring
    float ring = glow(abs(r-0.5-0.05*sin(t+mid)),0.01)*(0.5+high);

    // Flow ribbons
    float flow = sin(p.x*4.0 + t + bass*2.0)
               + sin(p.y*3.0 - t*1.2 + mid*2.0);
    flow /= 2.0;
    float ribbon = smoothstep(0.05,0.0,abs(flow));

    // Shatter background spice
    vec2 sp = uv*8.0*rot(t*0.2);
    float sh = 0.0;
    for(float i=0.0;i<4.0;i++){
        sh += shatter(sp + vec2(i*1.3, -i*0.7));
    }
    sh *= (0.3+0.7*high);

    // Energy mix
    float energy = ribbon*0.8 + core + ring*0.9 + sh*0.6;

    // Color
    float hue = t*0.1 + r*0.4 + mid*0.35 + sh*0.2;
    vec3 col = palette(hue);
    col *= energy*2.4;

    // Ambient
    col += vec3(0.03,0.04,0.06);

    // Vignette
    col *= smoothstep(1.1,0.3,r);

    fragColor = vec4(col,1.0);
}


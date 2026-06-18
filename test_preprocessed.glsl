#version 440 core

layout(location = 0) out vec4 fragColor;


layout(binding = 2) uniform IsfUniformBlock {
    vec2 iMouse;
};


layout(binding = 0) uniform AudioBlock {
float _isf_bass;
float _isf_mid;
float _isf_treble;
float _isf_total_energy;
float _isf_spectral_flux;
int _isf_beat;
float _isf_time;
float _isf_delta_time;
vec2 _isf_resolution;
float _isf_iAudioLevel_x;
float _isf_iAudioLevel_y;
float _isf_iAudio_total;
float _isf_iDate_x;
float _isf_iDate_y;
float _isf_iDate_z;
float _isf_iDate_w;
vec4[10] _isf_iChannelResolution;
vec4 _isf_iMouse;
int _isf_iMouseButton;
float _isf_iSampleRate;
vec2 _pad;
vec4 _isf_rand_frame;
} _isf_audio_block;
#define PASSINDEX 0

#define gl_FragCoord vec4(gl_FragCoord.x * (_isf_audio_block._isf_resolution.y > 0.0 ? 1080.0 / _isf_audio_block._isf_resolution.y : 1.0), 1080.0 - gl_FragCoord.y * (_isf_audio_block._isf_resolution.y > 0.0 ? 1080.0 / _isf_audio_block._isf_resolution.y : 1.0), gl_FragCoord.z, gl_FragCoord.w)

vec2 RENDERSIZE;
#define TIME _isf_audio_block._isf_time

#define TIMEDELTA _isf_audio_block._isf_delta_time

#define FRAMEINDEX int(_isf_audio_block._isf_time * 60.0)

vec4 DATE;
#define isf_FragNormCoord (gl_FragCoord.xy / RENDERSIZE)

#define vv_FragNormCoord isf_FragNormCoord

#define gl_FragColor fragColor

#define u_bass _isf_audio_block._isf_bass

#define u_mid _isf_audio_block._isf_mid

#define u_treble _isf_audio_block._isf_treble

#define u_energy _isf_audio_block._isf_total_energy

#define u_spectral_flux _isf_audio_block._isf_spectral_flux

#define u_beat _isf_audio_block._isf_beat

// ISF pixel fetching functions
#define IMG_THIS_PIXEL(img) texture(img, gl_FragCoord.xy / RENDERSIZE)

#define IMG_NORM_PIXEL(img, uv) texture(img, uv)

#define IMG_PIXEL(img, uv) texture(img, uv / RENDERSIZE)

// Custom varying/in offsets mapping
#define left_coord (isf_FragNormCoord + vec2(-1.0 / RENDERSIZE.x, 0.0))

#define right_coord (isf_FragNormCoord + vec2(1.0 / RENDERSIZE.x, 0.0))

#define above_coord (isf_FragNormCoord + vec2(0.0, 1.0 / RENDERSIZE.y))

#define below_coord (isf_FragNormCoord + vec2(0.0, -1.0 / RENDERSIZE.y))

#define lefta_coord (isf_FragNormCoord + vec2(-2.0 / RENDERSIZE.x, 0.0))

#define righta_coord (isf_FragNormCoord + vec2(2.0 / RENDERSIZE.x, 0.0))

#define leftb_coord (isf_FragNormCoord + vec2(-3.0 / RENDERSIZE.x, 0.0))

#define rightb_coord (isf_FragNormCoord + vec2(3.0 / RENDERSIZE.x, 0.0))

#define PI 3.1415927

// --- noise functions from https://www.shadertoy.com/view/XslGRr
// Created by inigo quilez - iq/2013
// License Creative Commons Attribution-NonCommercial-ShareAlike 3.0 Unported License.


const mat3 m = mat3( 0.00,  0.80,  0.60,
           		    -0.80,  0.36, -0.48,
             		-0.60, -0.48,  0.64 );
// ISF preamble variables and helper macros
float dot(float x, float y) { return x * y; }
// iChannel helper function placeholders for Naga transpiler compatibility

vec4 ichannel_sample_0(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_0(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_0(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_0(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_0(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_0(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_0(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_1(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_1(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_1(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_1(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_1(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_1(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_1(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_2(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_2(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_2(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_2(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_2(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_2(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_2(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_3(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_3(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_3(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_3(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_3(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_3(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_3(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_4(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_4(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_4(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_4(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_4(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_4(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_4(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_5(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_5(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_5(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_5(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_5(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_5(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_5(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_6(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_6(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_6(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_6(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_6(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_6(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_6(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_7(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_7(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_7(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_7(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_7(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_7(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_7(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_8(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_8(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_8(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_8(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_8(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_8(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_8(ivec2 uv, int lod) { return vec4(0.0); }

vec4 ichannel_sample_9(vec2 uv) { return vec4(0.0); }

vec4 ichannel_sample_9(vec3 uv) { return vec4(0.0); }

vec4 ichannel_sample_9(vec2 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_9(vec3 uv, float bias) { return vec4(0.0); }

vec4 ichannel_sample_lod_9(vec2 uv, float lod) { return vec4(0.0); }

vec4 ichannel_sample_lod_9(vec3 uv, float lod) { return vec4(0.0); }

vec4 ichannel_texel_fetch_9(ivec2 uv, int lod) { return vec4(0.0); }


float hash( float n ) {
    return fract(sin(n)*43758.5453);
}


float noise( in vec3 x ) { // in [0,1]
    vec3 p = floor(x);
    vec3 f = fract(x);

    f = f*f*(3.0-2.0*f);

    float n = p.x + p.y*57.0 + 113.0*p.z;

    float res = mix(mix(mix( hash(n+  0.0), hash(n+  1.0),f.x),
                        mix( hash(n+ 57.0), hash(n+ 58.0),f.x),f.y),
                    mix(mix( hash(n+113.0), hash(n+114.0),f.x),
                        mix( hash(n+170.0), hash(n+171.0),f.x),f.y),f.z);
    return res;
}


float fbm( vec3 p ) { // in [0,1]
    float f;
    f  = 0.5000*noise( p ); p = m*p*2.02;
    f += 0.2500*noise( p ); p = m*p*2.03;
    f += 0.1250*noise( p ); p = m*p*2.01;
    f += 0.0625*noise( p );
    return f;
}
// --- End of: Created by inigo quilez --------------------


vec2 sfbm2( vec3 p ) {
    return 2.0*vec2(fbm(p),fbm(p-327.67))-1.0;
}


    
void main() {
    RENDERSIZE = _isf_audio_block._isf_resolution.y > 0.0 ? _isf_audio_block._isf_resolution * (1080.0 / _isf_audio_block._isf_resolution.y) : _isf_audio_block._isf_resolution;
    DATE = vec4(_isf_audio_block._isf_iDate_x, _isf_audio_block._isf_iDate_y, _isf_audio_block._isf_iDate_z, _isf_audio_block._isf_iDate_w);

    float t = _isf_audio_block._isf_time*0.25;
    vec2 mouse = iMouse.xy / RENDERSIZE.xy;
    if (iMouse.x<0.0) 
         mouse = vec2(0.9,0.5)*vec2(cos(1.0*t)+0.5*sin(2.2*t),sin(1.1*t)+0.5*cos(1.9*t))/1.5;   
    else 
            mouse = 2.0*mouse-1.0;
	vec2 uv = 2.0*(gl_FragCoord.xy / RENDERSIZE.y-vec2(0.9,0.5));
    float a = 0.1*_isf_audio_block._isf_time, c=cos(a), s=sin(a); mat2 m = mat2(c,-s,s,c);
    
    vec4 col=vec4(0.0);
    // vec3 paint = vec3(0.7,0.5,0.4);
    vec3 paint = vec3(0.3,0.9,0.7);
    
    for(float z=0.0; z<1.0; z+= 1.0/7.0) {
        paint = 0.5+0.5*cos(4.0*2.0*3.1415927*z+vec3(0.0,2.0*3.1415927/3.0,-2.0*3.1415927/3.0));
        uv *= m;
        vec2 duv = vec2(0.8,0.5)*sfbm2(vec3(1.2*uv,3.0*z+_isf_audio_block._isf_time)) - 3.0*z*mouse;
    	float d = length(uv+duv)-1.2*(1.0-z),
              a = smoothstep(0.1,0.09,abs(d)); 
        d = 0.5*a+0.5*smoothstep(0.09,0.08,abs(d));
        col += (1.0-col.a)*vec4(d*paint*exp(-0.0*z),a);
        if (col.a>=0.9) break;
    }
	fragColor = col;
}

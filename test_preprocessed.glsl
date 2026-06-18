#version 440 core

layout(location = 0) out vec4 fragColor;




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

#define time iTime

#define PI 3.14159265359

#define NUM_BANDS 32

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
//#define REVERSED


float noise3D(vec3 p)
{
	return fract(sin(dot(p ,vec3(12.9898,78.233,12.7378))) * 43758.5453)*2.0-1.0;
}


vec3 mixc(vec3 col1, vec3 col2, float v)
{
    v = clamp(v,0.0,1.0);
    return col1+v*(col2-col1);
}


vec3 drawBands(vec2 uv)
{
  	uv = 2.0*uv-1.0;
    uv.x*=RENDERSIZE.x/RENDERSIZE.y;
    uv = vec2(length(uv), atan(uv.y,uv.x));
    
    //uv.x-=0.25;
    //uv.x = max(0.0,uv.x);
    
    uv.y -= 3.14159265359*0.5;
    vec2 uv2 = vec2(uv.x, uv.y*-1.0);
    uv.y = mod(uv.y,3.14159265359*2.0);
    uv2.y = mod(uv2.y,3.14159265359*2.0);
    
    vec3 col = vec3(0.0);
    vec3 col2 = vec3(0.0);
    
    float nBands = float(32);
    float i = floor(uv.x*nBands);
    float f = fract(uv.x*nBands);
    float band = i/nBands;
   	float s;
   	



    
    //cubic easing
    band *= band*band; 
    
    band = band*0.99;
    band += 0.01;
    
    s = ichannel_sample_0(vec2(band,0.25)).x;  
    
    if(band<0.0||band>=1.0){
        s = 0.0;
    }
    
    /* Gradient colors and amount here */
    const int nColors = 4;
    vec3[4] colors;  
    colors[0] = vec3(0.05,0.05,1.0);
    colors[1] = vec3(0.05,1.00,1.00);
    colors[2] = vec3(0.50,1.00,0.25);
    colors[3] = vec3(1.00,0.75,0.25);
 
    vec3 gradCol = colors[0];
    float n = float(nColors)-1.0;
    for(int i = 1; i < nColors; i++)
    {
		gradCol = mixc(gradCol,colors[i],(s-float(i-1)/n)*n);
    }
    
    float h = 3.14159265359*0.5;
    
    col += vec3(1.0-smoothstep(-0.5,0.0,uv.y-s*h));
    col *= gradCol;

    col2 += vec3(1.0-smoothstep(-0.5,0.0,uv2.y-s*h));
    col2*= gradCol;
    
    col = mix(col,col2,step(0.0,uv.y-3.14159265359));

    col *= smoothstep(0.125,0.375,f);
    col *= smoothstep(0.875,0.625,f); 
    
    col = clamp(col,0.0,1.0);
    
    return col;
}


void main() {
    RENDERSIZE = _isf_audio_block._isf_resolution.y > 0.0 ? _isf_audio_block._isf_resolution * (1080.0 / _isf_audio_block._isf_resolution.y) : _isf_audio_block._isf_resolution;
    DATE = vec4(_isf_audio_block._isf_iDate_x, _isf_audio_block._isf_iDate_y, _isf_audio_block._isf_iDate_z, _isf_audio_block._isf_iDate_w);

	vec2 uv = gl_FragCoord.xy / RENDERSIZE.xy;
    
    vec2 p = vec2(uv.x, uv.y+0.2);
	vec3 col = vec3(0.0);
    col += drawBands(p);//*smoothstep(1.0,0.5,uv.y);;
    
    vec3 ref = vec3(0.0);
    vec2 eps = vec2(0.0025,-0.0025);

    ref += drawBands(vec2(p.x,1.0-p.y)+eps.xx);
    ref += drawBands(vec2(p.x,1.0-p.y)+eps.xy);
    ref += drawBands(vec2(p.x,1.0-p.y)+eps.yy);
    ref += drawBands(vec2(p.x,1.0-p.y)+eps.yx);
    
    ref += drawBands(vec2(p.x+eps.x,1.0-p.y));
    ref += drawBands(vec2(p.x+eps.y,1.0-p.y));
    ref += drawBands(vec2(p.x,1.0-p.y+eps.x));
    ref += drawBands(vec2(p.x,1.0-p.y+eps.y));

    ref /= 8.0;
     
    float colStep = length(smoothstep(0.0,0.1,col));
    
    vec3 cs1 = drawBands(vec2(0.5,0.51));
    vec3 cs2 = drawBands(vec2(0.5,0.93));
        
    vec3 plCol = mix(cs1,cs2,length(p*2.0-1.0))*0.15*smoothstep(0.75,-0.25,length(p*2.0-1.0));
    vec3 plColBg = vec3(0.05)*smoothstep(1.0,0.0,length(p*2.0-1.0));
    vec3 pl = (plCol+plColBg)*smoothstep(0.5,0.65,1.0-uv.y);
    
    col += clamp(pl*(1.0-colStep),0.0,1.0);
    
    col += ref*smoothstep(0.125,1.6125,p.y); 
    
    col = clamp(col, 0.0, 1.0);

    float dither = noise3D(vec3(uv,_isf_audio_block._isf_time))*2.0/256.0;
    col += dither;
    
	fragColor = vec4(col,1.0);
}

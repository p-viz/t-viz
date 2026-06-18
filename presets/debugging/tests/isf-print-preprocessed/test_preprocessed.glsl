#version 440 core

layout(location = 0) out vec4 fragColor;


layout(binding = 2) uniform IsfUniformBlock {
    float intensity;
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
//	original blur implementation as v002.blur in QC by anton marini and tom butterworth, ported by zoidberg







float gray(vec4 n)
{
	return (n.r + n.g + n.b)/3.0;
}



void main() {
    RENDERSIZE = _isf_audio_block._isf_resolution.y > 0.0 ? _isf_audio_block._isf_resolution * (1080.0 / _isf_audio_block._isf_resolution.y) : _isf_audio_block._isf_resolution;
    DATE = vec4(_isf_audio_block._isf_iDate_x, _isf_audio_block._isf_iDate_y, _isf_audio_block._isf_iDate_z, _isf_audio_block._isf_iDate_w);

	if (0 == 0)	{
		vec4 color = ichannel_sample_0(gl_FragCoord.xy / RENDERSIZE);
		vec4 colorL = ichannel_sample_0(((gl_FragCoord.xy / RENDERSIZE) + vec2(-1.0 / RENDERSIZE.x, 0.0)));
		vec4 colorR = ichannel_sample_0(((gl_FragCoord.xy / RENDERSIZE) + vec2(1.0 / RENDERSIZE.x, 0.0)));
		vec4 colorA = ichannel_sample_0(((gl_FragCoord.xy / RENDERSIZE) + vec2(0.0, 1.0 / RENDERSIZE.y)));
		vec4 colorB = ichannel_sample_0(((gl_FragCoord.xy / RENDERSIZE) + vec2(0.0, -1.0 / RENDERSIZE.y)));

		vec4 colorLA = ichannel_sample_0(((gl_FragCoord.xy / RENDERSIZE) + vec2(-2.0 / RENDERSIZE.x, 0.0)));
		vec4 colorRA = ichannel_sample_0(((gl_FragCoord.xy / RENDERSIZE) + vec2(2.0 / RENDERSIZE.x, 0.0)));
		vec4 colorLB = ichannel_sample_0(((gl_FragCoord.xy / RENDERSIZE) + vec2(-3.0 / RENDERSIZE.x, 0.0)));
		vec4 colorRB = ichannel_sample_0(((gl_FragCoord.xy / RENDERSIZE) + vec2(3.0 / RENDERSIZE.x, 0.0)));

		float gx = (-1.0 * gray(colorLA)) + (-2.0 * gray(colorL)) + (-1.0 * gray(colorLB)) + (1.0 * gray(colorRA)) + (2.0 * gray(colorR)) + (1.0 * gray(colorRB));
		float gy = (1.0 * gray(colorLA)) + (2.0 * gray(colorA)) + (1.0 * gray(colorRA)) + (-1.0 * gray(colorRB)) + (-2.0 * gray(colorB)) + (-1.0 * gray(colorLB));

		float bright = pow(gx*gx + gy*gy,0.5);
		fragColor = color * bright * intensity * 10.0;
	}
	else	{
		vec4		sample0;
		vec4		sample1;
		vec4		sample2;
		if (0 == 1)	{
			sample0 = ichannel_sample_1(texOffsets[0]);
			sample1 = ichannel_sample_1(texOffsets[1]);
			sample2 = ichannel_sample_1(texOffsets[2]);
		}
		else if (0 == 2)	{
			sample0 = ichannel_sample_2(texOffsets[0]);
			sample1 = ichannel_sample_2(texOffsets[1]);
			sample2 = ichannel_sample_2(texOffsets[2]);
		}
		else if (0 == 3)	{
			sample0 = ichannel_sample_3(texOffsets[0]);
			sample1 = ichannel_sample_3(texOffsets[1]);
			sample2 = ichannel_sample_3(texOffsets[2]);
		}
		else if (0 == 4)	{
			sample0 = ichannel_sample_4(texOffsets[0]);
			sample1 = ichannel_sample_4(texOffsets[1]);
			sample2 = ichannel_sample_4(texOffsets[2]);
		}
		else if (0 == 5)	{
			sample0 = ichannel_sample_5(texOffsets[0]);
			sample1 = ichannel_sample_5(texOffsets[1]);
			sample2 = ichannel_sample_5(texOffsets[2]);
		}
		else if (0 == 6)	{
			sample0 = ichannel_sample_6(texOffsets[0]);
			sample1 = ichannel_sample_6(texOffsets[1]);
			sample2 = ichannel_sample_6(texOffsets[2]);
		}
		else if (0 == 7)	{
			sample0 = ichannel_sample_7(texOffsets[0]);
			sample1 = ichannel_sample_7(texOffsets[1]);
			sample2 = ichannel_sample_7(texOffsets[2]);
		}
		else if (0 == 8)	{
			sample0 = ichannel_sample_8(texOffsets[0]);
			sample1 = ichannel_sample_8(texOffsets[1]);
			sample2 = ichannel_sample_8(texOffsets[2]);
		}
		else if (0 == 9)	{
			sample0 = ichannel_sample_9(texOffsets[0]);
			sample1 = ichannel_sample_9(texOffsets[1]);
			sample2 = ichannel_sample_9(texOffsets[2]);
		}
		else if (0 == 10)	{
			sample0 = ichannel_sample_9(texOffsets[0]) * 3.0;
			sample1 = ichannel_sample_9(texOffsets[1]) * 3.0;
			sample2 = ichannel_sample_9(texOffsets[2]) * 3.0;
		}
		else	{
			sample0 = vec4(1,0,0,1);
			sample1 = vec4(1,0,0,1);
			sample2 = vec4(1,0,0,1);
		}
		vec4 final = vec4((sample0 + sample1 + sample2).rgb / (3.0), 1.0);
		if (0 == 10)	{
			vec4 edge = ichannel_sample_1(texOffsets[0]);
			final = min((final + final * edge)/(2.0-intensity), 1.0);
			
			//	do a color tweak – based on the v002 technicolor 3 style
			vec3 redmatte = vec3(final.r - ((final.g + final.b)/2.0));
			vec3 greenmatte = vec3(final.g - ((final.r + final.b)/2.0));
			vec3 bluematte = vec3(final.b - ((final.r + final.g)/2.0));

			redmatte = 1.0 - redmatte;
			greenmatte = 1.0 - greenmatte;
			bluematte = 1.0 - bluematte;

			vec3 red =  greenmatte * bluematte * final.r;
			vec3 green = redmatte * bluematte * final.g;
			vec3 blue = redmatte * greenmatte * final.b;

			final = vec4(red.r, green.g, blue.b, final.a);
		}
		fragColor = final;
	}
}

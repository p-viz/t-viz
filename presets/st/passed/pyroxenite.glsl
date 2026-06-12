const int ry_p_px = 3;
vec3 cam_pos = vec3(0.0, 0.0, 0.0);
vec3 sun_dir = vec3(0.1, 0.3, -.5);
float aperture = 0.8;

vec3 random3(vec3 c) {
	float j = 4096.0*sin(dot(c,vec3(17.0, 59.4, 15.0)));
	vec3 r;
	r.z = fract(512.0*j);
	j *= .125;
	r.x = fract(512.0*j);
	j *= .125;
	r.y = fract(512.0*j);
	return r-0.5;
}

/* skew constants for 3d simplex functions */
const float F3 =  0.3333333;
const float G3 =  0.1666667;

float smin( float a, float b, float k )
{
    k *= log(2.0);
    float x = b-a;
    return abs(x/k) > 10.0 ? min(a, b) : a + x/(1.0-exp2(x/k));
}

/* 3d simplex noise */
float simplex3d(vec3 p) {
	 /* 1. find current tetrahedron T and it's four vertices */
	 /* s, s+i1, s+i2, s+1.0 - absolute skewed (integer) coordinates of T vertices */
	 /* x, x1, x2, x3 - unskewed coordinates of p relative to each of T vertices*/
	 
	 /* calculate s and x */
	 vec3 s = floor(p + dot(p, vec3(F3)));
	 vec3 x = p - s + dot(s, vec3(G3));
	 
	 /* calculate i1 and i2 */
	 vec3 e = step(vec3(0.0), x - x.yzx);
	 vec3 i1 = e*(1.0 - e.zxy);
	 vec3 i2 = 1.0 - e.zxy*(1.0 - e);
	 	
	 /* x1, x2, x3 */
	 vec3 x1 = x - i1 + G3;
	 vec3 x2 = x - i2 + 2.0*G3;
	 vec3 x3 = x - 1.0 + 3.0*G3;
	 
	 /* 2. find four surflets and store them in d */
	 vec4 w, d;
	 
	 /* calculate surflet weights */
	 w.x = dot(x, x);
	 w.y = dot(x1, x1);
	 w.z = dot(x2, x2);
	 w.w = dot(x3, x3);
	 
	 /* w fades from 0.6 at the center of the surflet to 0.0 at the margin */
	 w = max(0.6 - w, 0.0);
	 
	 /* calculate surflet components */
	 d.x = dot(random3(s), x);
	 d.y = dot(random3(s + i1), x1);
	 d.z = dot(random3(s + i2), x2);
	 d.w = dot(random3(s + 1.0), x3);
	 
	 /* multiply d by w^4 */
	 w *= w;
	 w *= w;
	 d *= w;
	 
	 /* 3. return the sum of the four surflets */
	 return dot(d, vec4(52.0));
}


float sphere_sdf(vec3 pos, vec3 center, float radius)
{
    vec3 diff = pos - center;
    return sqrt(dot(diff, diff)) - radius;
}
vec3 repeat(vec3 pos, float side ){
    pos += vec3(side / 2.) + iTime;
    pos = fract(pos / side) * side;
    return pos - vec3(side/2.);
}

float sdf(vec3 pos)
{
   pos = repeat(pos, 10.0);
   vec3 center = vec3(1.0,5.0, 4.0); 
   return smin(
   sphere_sdf(pos, center + vec3(sin(iTime) * 1.2, cos(iTime) * 1.2, 0.1), 0.5),
   sphere_sdf(pos, center, 1.0), 0.1);
}


vec3 screen_pos(
    float i, float j,
    float height, float dist)
{
   return vec3(
   height * i / iResolution.y,
   dist,
   height * j / iResolution.y
   );
}

float random (in vec2 st) {
    return fract(sin(dot(st.xy,
                         vec2(12.9898,78.233)))
                 * 43758.5453123) - .5;
}

vec3 march(vec3 ray_start, vec3 dir, float step_norm, vec2 uv){
   vec3 pos = ray_start + step_norm * dir;
   for (int i = 0; i < 50; i += 1){
       step_norm = sdf(pos);
       pos += step_norm * dir;
       float freq = .5;
       dir += .01 * simplex3d(vec3(uv.x, uv.y, iTime/10.0));
   }
   return pos;
}

float fullMarch(vec3 target, vec2 fragCoord, int ray_i){
       vec2 seed = fragCoord.xy + iResolution.y * .3 * vec2(ray_i);
       vec2 seed2 = vec2(random(seed), random(3.0 + 5.0 * seed));
       vec3 ray_start = (
       cam_pos + aperture * vec3(
           random(seed2),
           0.0,
           random(vec2(seed2.y, -seed2.x))
       ));
       vec3 dir = target - ray_start;
       dir = dir / sqrt(dot(dir,dir));
       vec3 pos= march(ray_start, dir, 1e-1, fragCoord / iResolution.xy);
       int collision =  int(sdf(pos) < 1e-4);
       float dist = sphere_sdf(pos, ray_start, 0.0) - 4.0;
       vec3 n = vec3(
        sdf(pos + 1e-4 * vec3(1.0, 0.0, 0.0)),
        sdf(pos + 1e-4 * vec3(0.0, 1.0, 0.0)),
        sdf(pos + 1e-4 * vec3(0.0, 0.0, 1.0))
       );
       n = n/sqrt(dot(n, n));// * float(collision);
       vec3 rgb = vec3(1.0);
       sun_dir = vec3(cos(float(ray_i)), sin(float(ray_i)) + sin(iTime), -1.0 + cos(iTime));
       sun_dir /= sqrt(dot(sun_dir, sun_dir));
       float db = texture(iChannel0, vec2(0.1, 0.0)).x;
       return mix(pow(dot(sun_dir, n), 1.0), 0.0, dist / (500.0 * db + 5.0));
}

void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
   vec2 screen_px = fragCoord - iResolution.xy/2.0;
   vec3 target = screen_pos(
    screen_px.x,
    screen_px.y,
    32.0,
    30.5);
   sun_dir = sun_dir / sqrt(dot(sun_dir, sun_dir));
   vec3 col = vec3(
       fullMarch(target, fragCoord, 0),
       fullMarch(target, fragCoord, 1),
       fullMarch(target, fragCoord, 2)
   );
   fragColor = vec4((col), 1.0);
}
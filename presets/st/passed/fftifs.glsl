//#define MAX_ITER 20
#define MAX_ITER 50

mat3 rotationMatrix(vec3 axis, float angle) {
    axis = normalize(axis);
    float s = sin(angle);
    float c = cos(angle);
    float oc = 1.0 - c;

    return mat3(oc * axis.x * axis.x + c,           oc * axis.x * axis.y - axis.z * s,  oc * axis.z * axis.x + axis.y * s,
                oc * axis.x * axis.y + axis.z * s,  oc * axis.y * axis.y + c,           oc * axis.y * axis.z - axis.x * s,
                oc * axis.z * axis.x - axis.y * s,  oc * axis.y * axis.z + axis.x * s,  oc * axis.z * axis.z + c);
}


float udBox( vec3 p, vec3 b )
{
  return length(max(abs(p)-b,0.0));
}

mat3 ir;

vec2 DE(vec3 p) 
{
	vec3 p_o = p;
    float d = 1e10;
    
    float s = 1.; //sin(iTime /60.0) / 10.0 + 0.6;
    vec3 t = vec3(0.1 + 0.2 * iMouse.xy/iResolution.xy, 0.1 + 0.1 * sin(iTime/5000.));
    
    
    float xcoord = pow(fract(length(p - t)/3.),2.0);
                       
    vec2 texuv = vec2(xcoord, 0.5);
    float fft = texture(iChannel0, texuv).r;
	fft = pow(fft, 4.0);
	fft *= pow(1.0 - xcoord, 0.2);
    
    for ( int i = 0; i < 6; i ++)
    {
        float thickness = 0.3 * fft + 0.002;
        vec3 dim = vec3(thickness, 0.9, thickness);

        p -= t*s;
        p = (ir * (p-t/s));
        float sp = s;// * (fft*10.0);
     	d = min	(d, udBox(p*sp, dim/sp  )/sp ) ;

 		p = abs(p);
        
        
                              
        float circleSize =  fft / 10.; // (sin(iTime + length(p_o) * 5.) ) + 0.01;
        
        d = min(d, length(p - t) - circleSize/s);
        s *= s;
		
    }


    return vec2(d,fft);
}


vec3 gradient(vec3 p) {
	vec2 e = vec2(0., 0.001);

	return normalize(
		vec3(
			DE(p+e.yxx).x - DE(p-e.yxx).x,
			DE(p+e.xyx).x - DE(p-e.xyx).x,
			DE(p+e.xxy).x - DE(p-e.xxy).x
		)
	);
}




//https://iquilezles.org/articles/fog
vec3 applyFog( in vec3  rgb,      // original color of the pixel
               in float distance, // camera to point distance
               in vec3  rayDir,   // camera to point vector
               in vec3  sunDir )  // sun light direction
{
    
    const vec3 fog0 = vec3(0,1,1);
    const vec3 fog1 = vec3(1,0,1);
    
    float b = 0.9;
    float fogAmount = 1.0 - exp( -distance*b );
    float sunAmount = abs(dot( rayDir, sunDir ));
    vec3  fogColor  = mix(fog1, fog0, pow(sunAmount,1.0) );
    return mix( rgb, fogColor, fogAmount );
}


void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
	vec2 uv = fragCoord.xy / iResolution.xy;
    uv -= 0.5;
    float aspect = iResolution.x/iResolution.y;
    uv.x *= aspect;
    
    vec3 cam = vec3(0,0,  - 3.0);
    vec3 ray = normalize( vec3(uv, 1.0));
    
    vec3 color = vec3(0.1, 0.1, 0.2);
    vec3 p;
    float depth = 0.0;
    bool hit = false;
    float iter = 0.0;
    
    float fog = 0.0;
    vec3 sun = normalize( vec3(-1,-1,1));

    vec3 axis = vec3(sin(iTime/600.0),
                     sin(iTime/100.0),
                     sin(iTime/500.0));
    
    ir = rotationMatrix(axis, iTime/100.0 + 6.);
    
    mat3 mv = rotationMatrix(vec3(0,1,0), iTime/10.0);
        
    cam = mv * cam;
    ray = mv * ray;
       
    vec2 de_ret;
    for( int i= 0; i < MAX_ITER; i ++) {
        p = depth * ray + cam;
        de_ret = DE(p);
        
  
        	depth += de_ret.x;
         
        
        if (  de_ret.x < 0.001)
        {
        	hit = true;
            break;
        }
        
        iter ++;
    }
    float fakeAO = 1.0 - iter / float(MAX_ITER);    
    vec3 n = gradient(p);
    

	color = applyFog(vec3(1.0), depth, ray, sun) ;

        
    if (hit) {

      	//color = vec3(fract(length(p/4.)));
		//color *= dot(ray, -n);
      	//fakeAO = de_ret.y;
   		 color +=  vec3(de_ret.y) + 0.2 ;

    }
    
    float sk = 0.6;
    color *= sk+ (1.0-sk) *fakeAO;
    
    //color = vec3(fakeAO);
     //color = pow(color, vec3(0.5));
    
	fragColor = vec4(color ,1.0);
}




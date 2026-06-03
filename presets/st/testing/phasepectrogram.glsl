


void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
    // create pixel coordinates
	vec2 uv = fragCoord.xy / iResolution.xy;

    // the sound texture is 512x2
    int tx = int(uv.x*512.0);
  	float col1 = 0.0;
    float col3 = 0.0;
  	float col2 = 0.0;

    // second row is the sound wave, one texel is one mono sample
    int deltat=20;
    
    for (int i=0; i<= 512-3*deltat; i++)
    {
    float k=texelFetch( iChannel0, ivec2(i,1), 0 ).x;
    float l1=texelFetch( iChannel0, ivec2(i+deltat,1), 0 ).x;
    float l2=texelFetch( iChannel0, ivec2(i+2*deltat,1), 0 ).x;
    float l3=texelFetch( iChannel0, ivec2(i+3*deltat,1), 0 ).x;
    // add wav form on top	
	col1 =max(col1, sqrt(0.0025/sqrt(
    (k - (uv.y*0.5 + 0.25))*(k - (uv.y*0.5 + 0.25))+(l1-(0.5*uv.x+0.25))*(l1-(0.5*uv.x+0.25)))
    ));
    col2 =max(col2, sqrt(0.0025/sqrt(
    (k - (uv.y*0.5 + 0.25))*(k - (uv.y*0.5 + 0.25))+(l2-(0.5*uv.x+0.25))*(l2-(0.5*uv.x+0.25)))
    ));
    col3 =max(col3, sqrt(0.0025/sqrt(
    (k - (uv.y*0.5 + 0.25))*(k - (uv.y*0.5 + 0.25))+(l3-(0.5*uv.x+0.25))*(l3-(0.5*uv.x+0.25)))
    ));
	}
	// output final color
	fragColor = vec4(col1,col2,col3,1.0);
}
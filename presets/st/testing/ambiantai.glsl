//TODO Test with lighter background colors
float distFromMiddle(float n){
    return abs(.5-n);
}

void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
    // Normalized pixel coordinates (from 0 to 1)
    vec2 uv = fragCoord/iResolution.xy;
    
    // move image right, flip left horizontally
    if (uv.x < .5){
    	uv.x = -uv.x+.5;        
    }else{
     	uv.x = uv.x-.5;        
    }    
    
    // Time varying pixel color
    float t = iTime/5.;    
    vec3 col = vec3(
        .2+.2*sin(t),
        .2-.2*tan(t),
        .2+.9*sin(t));
    
    //Apply FFT
	float s = texture(iChannel0, (uv.xy*.333)).r;
    col *= s/distFromMiddle(uv.y);
    col *= .22;
    
    // Output to screen
    fragColor = vec4(col,1.);
    
}
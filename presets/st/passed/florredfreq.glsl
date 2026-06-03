void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
    vec2 uv = (fragCoord -.5*iResolution.xy)/iResolution.y;

    
    float f = 64.;
    float s = 512.;
    float x = floor(f*abs(uv.x));
    float y = floor(f*abs(uv.y));
    float i = x+y*14.0;
    float amp = 2.5*texture(iChannel0, vec2(i/s,0.0)).r-0.2;

    vec3 col = 0.5+0.5*cos(3.0*uv.xyx+vec3(0,2,4));
    
    col *= amp;length(fract(uv*10.0));

    // Output to screen
    fragColor = vec4(col,1.0);
}
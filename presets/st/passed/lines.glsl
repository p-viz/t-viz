void mainImage( out vec4 fragColor, in vec2 fragCoord )
{
    vec2 uv = (fragCoord*2.-iResolution.xy)/iResolution.y;
    vec2 uv1 = (fragCoord*2.-iResolution.xy)/iResolution.y;
    uv += cos(sin(iTime)+uv.x)*sin(cos(iTime)+uv);
    uv /= (uv.x);
    
    float d = length(cos(atan(uv.y*10.)));
    float e = length(uv1*sin(iTime));
    
    float r = e*d; r /= abs(sin(iTime));
    float g = e*d; g /= abs(cos(1.));
    float b = d; b *= abs(atan(iTime)+1.);
    vec3 col = vec3(r,g,b);

    float beat_glow = (u_beat > 0) ? 1.5 : 1.0;
    fragColor = vec4(r * beat_glow, g * beat_glow, b * beat_glow, 1.0);
}
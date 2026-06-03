 
//Defines our range of colors
vec3 palette( float t ) {
    vec3 a = vec3(0.938, 0.328, 0.718); //Controls Brightness
    vec3 b = vec3(0.759, 0.538,0.428); //Controls Contrast
    vec3 c = vec3(0.388, 0.388,0.296);       //How quick do the colors change?
    vec3 d = vec3(2.538,2.478,0.168);    //Where the colors are

    return a + b*cos( 6.28318*(c*t+d) );
}

//Define the dot product for use of some of the functions from here: https://iquilezles.org/articles/distfunctions2d/
float dot2( in vec2 v ) { return dot(v,v); }


//Function for outputting shape


float sdStar( in vec2 p, in float r, in int n, in float m)
{
    // next 4 lines can be precomputed for a given shape
    float an = 3.141593/float(n);
    float en = 3.141593/m;  // m is between 2 and n
    vec2  acs = vec2(cos(an),sin(an));
    vec2  ecs = vec2(cos(en),sin(en)); // ecs=vec2(0,1) for regular polygon

    float bn = mod(atan(p.x,p.y),2.0*an) - an;
    p = length(p)*vec2(cos(bn),abs(sin(bn)));
    p -= r*acs;
    p += ecs*clamp( -dot(p,ecs), 0.0, r*acs.y/ecs.y);
    return length(p)*sign(p.x);
}
//Function for turning the iChannel values into an easy to use float.
float getVolumeSum()
{
    float volume = 0.0;

    for (int i = 0; i < 32; i++)
    {
        float x = float(i) / 31.0;   // goes from 0.0 to 1.0
        float datapoint = texture(iChannel0, vec2(x, 0.25)).r;
        volume += datapoint;
    }

    return volume;
}

void mainImage( out vec4 fragColor, in vec2 fragCoord ){
    //Sets the coordinate system of our graph to 0,0 at the center, bounded by -1,1 on each axis
    vec2 uv = (fragCoord * 2.0 - iResolution.xy) / iResolution.y;
    vec2 uv0 = uv;
    vec3 finalColor = vec3(0.0);
    
    
    float volume = pow(getVolumeSum(), 0.5);
    volume = (floor(volume * 2.0) / 10.0)*1.0;
    //volume=1.0;
    //Define the shape we want to display, this is where you will implement your art
    //Use the variable iTime to add motion to your art!
    float shape1 = sdStar(uv0, sin(iTime), 7, 18.0)*10.0;
    vec3 col = palette(shape1);

    // Output to screen
    finalColor = col/(volume*1.5);
    fragColor = vec4(finalColor,1.0);
}
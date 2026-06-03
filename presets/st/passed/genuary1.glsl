#define so texture(iChannel0,vec2(.5,0.)).r

mat2 rot(float a) {
    a=radians(a);
    float s=sin(a), c=cos(a);
    return mat2(c,s,-s,c);
}


vec3 fractal(vec2 p) {
    p/=1.-p.y;
    float a=floor(iTime*.3);
    p*=rot(45.*a);  
    vec2 p2=p;
    p*=.3+asin(.9*sin(iTime*.5))*.2;
    p.y-=a;
    p.x+=iTime*.3+so*.2;
    p=fract(p*.5);
    float m=1000.;
    float it=0.;
    for (int i=0; i<8; i++) {
        float s=sign(p.y);
        p=abs(p)/clamp(abs(p.x*p.y),.5,1.)-1.-mod(floor(iTime*.2),3.)*.5;
        float l=abs(p.x+asin(.9*sin(length(p)*20.))*.3);
        m=min(m,l);
        if (m==l) {
            it=float(i);
        }

    }
    float f=smoothstep(.015,.01,m*.5);
    f*=step(-p2.y*.0+p2.x+it*.1-.4+sin(p.y*2.)*.1,.0);
    vec3 col=normalize(vec3(1.,.0,.5));
    col.rb*=rot(length(p2+it*.5)*200.+iTime*10.);
    col=normalize(col+.5)+step(.5,fract(p2.y*50.))*.5;
    return 2.-10.*col*(f*.9+.1)*(1.5-so*2.);
}


void mainImage(out vec4 fragColor, in vec2 fragCoord)
{
    vec2 uv = fragCoord / iResolution.xy - .5;
    uv.x*=iResolution.x/iResolution.y;
    uv*=1.+so*.1;
    int aa = 3; 
    float f=max(abs(uv.x),abs(uv.y));
    vec2 pixelSize = .01 / normalize(iResolution.xy) / float(aa) * f;
    vec3 col = vec3(0.0); 

    for (int i = -aa; i <= aa; i++)
    {
        for (int j = -aa; j <= aa; j++)
        {
            vec2 offset = vec2(float(i), float(j)) * pixelSize;
            col += fractal(uv + offset); 
        }
    }

    float totalSamples = float((aa * 2 + 1) * (aa * 2 + 1)); 
    col /= totalSamples;
    col*=exp(-1.5*f);

    fragColor = vec4(col, 1.0);
}

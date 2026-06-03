// Audio Visualiser v0.1 by Sadeghi 
// All rights reserved - Sadeghi-Alavi
// Please allow microphone permission in your browser in order to use Audio Visualiser


void mainImage(out vec4 fragColor, in vec2 fragCoord) 
{
    
    vec2 uv = (fragCoord - 0.5*iResolution.xy)/iResolution.y;
    
    
    float bass = texture(iChannel0, vec2(0.01, 0.25)).x;
    float mid = texture(iChannel0, vec2(0.5, 0.25)).x;
    float treble = texture(iChannel0, vec2(0.99, 0.25)).x;
    
    
    float pulse = 0.5 + 0.5*sin(iTime*1.5) * smoothstep(0.1, 0.5, bass*2.0);
    
    
    float radius = 0.2 + 0.01*pulse + 0.05*mid;
    
    
    float dist = length(uv) - radius + 0.05*treble*sin(20.0*length(uv)-iTime*5.0);
    
    
    float glow = 1.0+ (0.02 + 0.05*bass) / abs(dist);
    
    
    vec3 col = 0.15 + 0.1*cos(iTime + uv.xyx + vec3(0.0, 2.0 + 5.0*mid, 4.0 + 3.0*treble));
    
    
    col *= glow * (0.15 + pulse*0.5 + bass);
    
    
    
    
    
   
    float particleIntensity = treble * 0.8;
    if (particleIntensity > 0.01) {
       
        float particleSpeed = iTime * 2.0 + treble * 10.0;
        vec2 particleUV = uv * 2.0; 
        
      
        float noise = fract(sin(dot(particleUV + vec2(particleSpeed, 0.0), vec2(12.9898, 78.233))) * 43758.5453);
        noise = fract(noise * (1.0 + treble * 50.0));
        
       
        float mask = smoothstep(radius - 0.1, radius + 0.1, length(uv));
        
       
        vec3 particleColor = vec3(0.8, 0.9, 1.0) * noise * particleIntensity * mask;
        col += particleColor * (0.5 + 0.5*sin(iTime*3.0));
    }
    
    fragColor = vec4(col, 1.0);
}
    
 

  
  

 
    

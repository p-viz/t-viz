void mainImage(out vec4 fragColor, in vec2 fragCoord)
{
    vec2 uv = fragCoord / iResolution.xy;
    float amp = texture(iChannel0, vec2(uv.x, 0.5)).r - 0.25;

    // you can modify these
    int color[3] = int[3](255, 255, 255); // RGB COLORS
    float height = 0.5;
    float thickness = 0.004;
    bool baseLine = true;
    bool fillWaveform = true;
 
    //but not these
    float center = 0.5;
    float yTop = center + amp * height;
    float yBot = center - amp * height;
    vec3 transfColors = vec3(float(color[0]) / 255.0, float(color[1]) / 255.0, float(color[2]) / 255.0);
    
    if(fillWaveform){
        float alpha = 0.0;
        
        if(abs(amp) < 0.002 && baseLine) alpha = smoothstep(thickness, 0.0, abs(uv.y - center));
        else
        {
            float fill = step(min(yTop, yBot), uv.y) * step(uv.y, max(yTop, yBot));

            float edgeTop = smoothstep(0.0, thickness, max(yTop, yBot) - uv.y);
            float edgeBot = smoothstep(0.0, thickness, uv.y - min(yTop, yBot));

            alpha = fill * edgeTop * edgeBot;
        }
        fragColor = vec4(transfColors * alpha, alpha);
    }else{
        float line = 0.0;
        
        if(abs(amp) < 0.002 && baseLine) line = smoothstep(thickness, 0.0, abs(uv.y - center));
        else line = smoothstep(thickness, 0.0, min(abs(uv.y - yTop), abs(uv.y - yBot)));

        fragColor = vec4(transfColors * line, line);
    }
}
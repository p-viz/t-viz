// Configuration premium avec rendu net
const vec3 GOLD_COLOR = vec3(1.0, 0.8, 0.0);         // Or brillant
const vec3 PURPLE_COLOR = vec3(0.4, 0.2, 0.6);       // Violet
const vec3 BACKGROUND_COLOR = vec3(0.05, 0.02, 0.1); // Fond très sombre

const float BAR_COUNT = 24.0;
const float BAR_WIDTH = 0.85;
const float BAR_SPACING = 0.05;
const float FREQ_COUNT = 512.0;
const float PI = 3.14159265359;

// Fonction pour des contours nets
float sharpBar(float pos, float width) {
    float edge = fwidth(pos) * 2.0;
    return smoothstep(-edge, edge, width - abs(pos));
}

void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = fragCoord / iResolution.xy;
    
    // Position de barre avec espacement précis
    float barPos = uv.x * BAR_COUNT;
    float barIndex = floor(barPos);
    float barLocal = fract(barPos);
    
    // Hauteur de la barre
    float barHeight = texelFetch(iChannel0, ivec2(barIndex * FREQ_COUNT / BAR_COUNT, 0), 0).r;
    barHeight = pow(barHeight, 0.6) * 1.3;
    barHeight = min(barHeight, 1.0);
    
    // Masque horizontal net avec espacement
    float barMask = sharpBar(barLocal - 0.5, BAR_WIDTH * 0.5);
    
    // Masque vertical net
    float barTop = 1.0 - barHeight;
    float verticalMask = step(barTop, uv.y);
    
    // Effet de dégradé vertical subtil
    float gradient = smoothstep(barTop, barTop + barHeight * 0.3, uv.y);
    
    // Couleur avec dégradé or en haut
    vec3 barColor = mix(PURPLE_COLOR, GOLD_COLOR, gradient * barHeight);
    
    // Contour doré brillant
    float topEdge = abs(uv.y - barTop);
    float glowEdge = smoothstep(0.005, 0.0, topEdge) * barMask * barHeight;
    
    // Assemblage final net
    vec3 color = BACKGROUND_COLOR;
    color = mix(color, barColor, barMask * verticalMask);
    color += GOLD_COLOR * glowEdge * 2.0;
    
    // Contraste élevé pour un rendu net
    color = pow(color, vec3(0.8));
    
    fragColor = vec4(color, 1.0);
}
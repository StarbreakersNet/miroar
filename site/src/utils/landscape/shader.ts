export const VERTEX_SHADER = `
attribute vec2 corner;
void main() { gl_Position = vec4(corner, 0., 1.); }`;

/** Positions in CSS pixels, y going up from the horizon. The lake is the same scene, mirrored. */
export const FRAGMENT_SHADER = `
precision highp float;
uniform vec2 size;
uniform float pixelRatio, time, horizon, night, day;
uniform vec2 sun;
uniform float sunRadius;
uniform float frameAlpha, frameHalfWidth, frameHeight;
uniform float boatX, reflectionX, boatAlpha;
uniform vec3 skyTop, skyMiddle, skyLow, farRidge, nearRidge;

const vec3 PINK = vec3(.976, .659, .831);
const vec3 MAGENTA = vec3(.753, .149, .827);

float hash1(float n) { return fract(sin(n * 127.1) * 43758.5453); }
float hash2(vec2 p) { return fract(sin(dot(p, vec2(41.3, 289.1))) * 45758.54); }

float noise(float x) {
  float i = floor(x), f = fract(x);
  f = f * f * (3. - 2. * f);
  return mix(hash1(i), hash1(i + 1.), f);
}

float ridge(float x, float seed) {
  return noise(x + seed) * .55 + noise(x * 2.1 + seed * 3.) * .28
    + noise(x * 4.7 + seed * 7.) * .12 + noise(x * 11. + seed) * .05;
}

float roundedBox(vec2 p, vec2 halfSize, float radius) {
  vec2 q = abs(p) - halfSize + radius;
  return length(max(q, 0.)) + min(max(q.x, q.y), 0.) - radius;
}

vec3 drawSky(vec2 p, float isReflection) {
  float height = clamp(p.y / horizon, 0., 1.);
  vec3 color = mix(skyLow, skyMiddle, smoothstep(0., .42, height));
  color = mix(color, skyTop, smoothstep(.3, 1., height));
  color += (vec3(.98, .5, .78) - color * .3) * exp(-length(p - sun) / (sunRadius * 2.3))
    * .55 * (1. - day * .55);
  if (isReflection < .5) {
    vec2 cell = floor(p / 3.);
    float star = step(.9985, hash2(cell)) * hash2(cell + 7.);
    color += star * night * smoothstep(.25, .7, height) * vec3(1., .85, .95);
  }
  return color;
}

vec3 drawSun(vec3 color, vec2 p) {
  vec2 d = p - sun;
  vec3 disc = mix(MAGENTA, PINK, smoothstep(-sunRadius, sunRadius, d.y));
  disc = mix(disc, vec3(1.), day);
  return mix(color, disc, smoothstep(1.6, -1.6, length(d) - sunRadius));
}

vec3 drawRidges(vec3 color, vec2 p) {
  float x = p.x / size.y;
  float scale = size.y * (1. - .45 * day);
  // The ridges step aside for the sun, as in the logo
  float gap = 1. - .72 * exp(-pow((p.x - sun.x) / (max(frameHalfWidth, sunRadius) * 2.), 2.));
  float far = ridge(x * 1.5, 3.) * scale * .36 * gap;
  float middle = ridge(x * 2.1, 11.) * scale * .24 * gap;
  float near = ridge(x * 3.1, 23.) * scale * .12 * gap * gap;
  vec3 farColor = mix(mix(farRidge, skyLow, .35), skyLow, .45 * (1. - clamp(p.y / (scale * .2), 0., 1.)));
  vec3 middleColor = mix(mix(farRidge, nearRidge, .5), skyLow, .35 * (1. - clamp(p.y / (scale * .12), 0., 1.)));
  color = mix(color, farColor, smoothstep(1.6, -1.6, p.y - far));
  color = mix(color, middleColor, smoothstep(1.6, -1.6, p.y - middle));
  return mix(color, mix(nearRidge, farRidge, .15), smoothstep(1.6, -1.6, p.y - near));
}

vec3 drawFrame(vec3 color, vec2 p) {
  vec2 q = vec2(p.x - sun.x, p.y);
  float width = max(4., frameHeight * .022);
  float outline = roundedBox(q, vec2(frameHalfWidth, frameHeight), min(26., frameHeight * .12));
  float stroke = abs(outline + width * .5) - width * .5;
  float slope = clamp((q.x / frameHalfWidth - q.y / frameHeight) * .5 + .8, 0., 1.);
  return mix(color, mix(PINK, MAGENTA, slope), smoothstep(1., -1., stroke) * frameAlpha);
}

vec3 drawBoat(vec3 color, vec2 p, float x) {
  float scale = min(size.x / 9., size.y / 7.);
  vec2 b = (p - vec2(x, 0.)) / scale;
  float edge = 3. / scale;
  float hull = max(max(b.y - .17, -b.y - .05), abs(b.x) - .46 - .55 * (b.y - .1));
  float mast = max(abs(b.x) - .016, max(b.y - 1.3, -b.y));
  float mainSail = max(max(-(b.x - .03), b.y - 1.25 + b.x * 2.1), .24 - b.y);
  float jib = max(max(b.x + .03, b.y - 1. - b.x * 2.4), .24 - b.y);
  color = mix(color, vec3(.15, .04, .14), smoothstep(edge, -edge, min(hull, mast)) * boatAlpha);
  color = mix(color, vec3(1., .93, .96), smoothstep(edge * 2., -edge, mainSail) * boatAlpha);
  return mix(color, vec3(.98, .66, .83), smoothstep(edge * 2., -edge, jib) * boatAlpha);
}

vec3 drawScene(vec2 p, float boat, float isReflection) {
  vec3 color = drawRidges(drawSun(drawSky(p, isReflection), p), p);
  color = drawFrame(color, p);
  return boatAlpha > .001 ? drawBoat(color, p, boat) : color;
}

vec3 drawLake(float x, float below) {
  float depth = below / (size.y - horizon + 1.);
  float ripple = sin(below * .55 / (1. + depth * 3.) + time * 1.1) * .6
    + sin(below * .23 + x * .012 - time * .8) * .7
    + sin(x * .03 + below * .09 + time * .6) * .4;
  vec2 mirrored = vec2(x + ripple * (1. + depth * 7.), below * 1.02 + ripple * (1. + depth * 3.));
  vec3 color = drawScene(mirrored, reflectionX, 1.);
  color = mix(color, mix(vec3(.09, .03, .09), vec3(.98, .86, .93), day), mix(.34, .5, depth));

  float fromSun = abs(x - sun.x + ripple * 5.) / (sunRadius * (1.05 - depth * .7));
  float bars = step(.5, fract(sqrt(below / size.y) * 15. - .18));
  color += vec3(.95, .4, .8) * bars * smoothstep(1., .86, fromSun) * (1. - depth) * .62
    * (1. - day * .8) * (.5 + .5 * smoothstep(3.2, 0., sun.y / sunRadius));

  float line = smoothstep(2.2, .6, below) * exp(-abs(x - sun.x) / (size.x * .3)) * .9;
  return mix(color, mix(vec3(.96, .45, .85), vec3(1.), day), line);
}

void main() {
  vec2 p = gl_FragCoord.xy / pixelRatio;
  float up = p.y - (size.y - horizon);
  vec3 color = up >= 0. ? drawScene(vec2(p.x, up), boatX, 0.) : drawLake(p.x, -up);
  // A little noise hides the bands of these slow gradients
  gl_FragColor = vec4(color + (hash2(gl_FragCoord.xy) - .5) / 170., 1.);
}`;

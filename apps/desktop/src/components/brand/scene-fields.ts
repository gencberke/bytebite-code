// What lies behind a scene's figures, as GLSL. Each field is one function for the renderer's first
// pass: at `p`, in scene heights with y downward, it gives a density for the ink ramp, or in `mark`
// a character to use as it is, with `ink` as its strength. `cell` counts characters from the top left.
import type { SceneField } from './scene-definition'

const NOISE = `
float hash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * 0.1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(
    mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x),
    mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x),
    f.y);
}
float layered(vec2 p) {
  return 0.53 * noise(p) + 0.27 * noise(p * 2.1 + 7.0) + 0.14 * noise(p * 4.3 + 3.0) + 0.06 * noise(p * 8.7);
}`

// Light on water seen from above: a slow net of bright lines with a softer glow beside them,
// stronger toward the light.
const WATER = `
float water(vec2 p, float aspect) {
  vec2 q = p * 8.0;
  float t = uTime * 0.1;
  q += 0.6 * vec2(sin(q.y * 0.9 + t), cos(q.x * 0.8 - t * 0.8));
  float wave = sin(q.x * 1.9 + t) + sin(q.y * 2.3 - t * 1.3) + sin((q.x + q.y) * 1.4 + t * 0.7);
  float ridge = 1.0 - abs(wave) / 3.0;
  float lines = 0.36 * pow(ridge, 16.0) + 0.5 * 0.17 * ridge * ridge * ridge * ridge;
  float light = 1.0 - smoothstep(0.0, 1.3, distance(p, vec2(0.76 * aspect, 0.05)));
  return lines * (0.25 + 0.75 * light);
}`

export const sceneFieldShaders: Record<SceneField, string> = {
  water: `${WATER}
float field(vec2 p, vec2 cell, float aspect, inout float mark, inout float ink) {
  return water(p, aspect);
}`,
  // Stars that twinkle slowly. The Milky Way is only more and fainter stars, never a tint.
  stars: `${NOISE}
float field(vec2 p, vec2 cell, float aspect, inout float mark, inout float ink) {
  float pick = hash(cell);
  float size = hash(cell + 71.0);
  float across = p.y - 0.95 + 0.62 * p.x / aspect + 0.12 * sin(p.x * 3.0);
  float dust = exp(-pow(across * 2.3, 2.0)) * smoothstep(0.3, 0.75, layered(p * 3.2 + vec2(uTime * 0.004, 0.0)));
  float twinkle = 0.5 + 0.5 * sin(uTime * (0.3 + size) + size * 60.0);
  if (pick > 0.9945) return mix(0.25, 0.95, size * size) * mix(0.45, 1.0, twinkle);
  if (pick < 0.2 * dust) return 0.1 + 0.16 * size * dust;
  return 0.0;
}`,
  // Still water with drops falling on it: rings that widen and fade, each time somewhere else.
  ripples: `${NOISE}${WATER}
float field(vec2 p, vec2 cell, float aspect, inout float mark, inout float ink) {
  float density = 0.55 * water(p * 0.8 + 3.0, aspect);
  for (int i = 0; i < 7; i++) {
    float drop = float(i);
    float turn = uTime / (9.0 + drop * 0.7) + drop * 0.37;
    float age = fract(turn);
    float count = mod(floor(turn), 512.0);
    vec2 middle = vec2(hash(vec2(drop, count)) * aspect, hash(vec2(count, drop + 9.0)));
    float away = distance(p, middle);
    for (int ring = 0; ring < 3; ring++) {
      float radius = age * 0.3 - float(ring) * 0.035;
      if (radius <= 0.0) continue;
      float edge = (away - radius) / 0.0055;
      density += 0.62 * exp(-edge * edge) * pow(1.0 - age, 1.4) * (1.0 - 0.25 * float(ring));
    }
  }
  return density;
}`,
  // Grass leaning with gusts that cross it, and a flower here and there.
  grass: `${NOISE}
float field(vec2 p, vec2 cell, float aspect, inout float mark, inout float ink) {
  float pick = hash(cell);
  float gust = layered(vec2(p.x * 2.2 - uTime * 0.11, p.y * 1.7 + uTime * 0.02));
  float lean = gust * 2.0 - 1.0 + 0.35 * (hash(cell + 13.0) - 0.5);
  float growth = smoothstep(0.25, 0.8, layered(p * 3.0 + 20.0));
  if (pick > 0.9975) {
    mark = FLOWER;
    ink = 0.8;
  } else if (pick < 0.1 + 0.3 * growth) {
    mark = lean > 0.09 ? RISING : lean < -0.16 ? FALLING : UPRIGHT;
    ink = 0.16 + 0.5 * smoothstep(0.42, 0.72, gust);
  } else if (pick < 0.5) {
    mark = DOT;
    ink = 0.3;
  }
  return 0.0;
}`,
  // Thin streaks of high wind, drifting at different speeds.
  wind: `${NOISE}
float field(vec2 p, vec2 cell, float aspect, inout float mark, inout float ink) {
  float row = hash(vec2(cell.y, 3.0));
  float along = p.x * 1.6 - uTime * (0.02 + 0.03 * row);
  float streak = smoothstep(0.66, 0.84, noise(vec2(along * 1.8 + row * 40.0, cell.y * 0.37)));
  float calm = smoothstep(0.35, 0.65, layered(vec2(p.x * 1.3 - uTime * 0.01, p.y * 2.2)));
  return row > 0.62 ? 0.26 * streak * calm : 0.0;
}`
}

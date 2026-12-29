export const VERTEX = "attribute vec2 a; void main() { gl_Position = vec4(a, 0.0, 1.0); }";

const NOISE = `
float hash(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
float cloud(vec2 p) {
  return noise(p) * 0.55 + noise(p * 2.1 + 7.0) * 0.3 + noise(p * 4.3 + 3.0) * 0.15;
}`;

const MARK = `
const float THICK = 0.58;
const float FLAT = 1.3;
vec3 tint(int i) {
  return i == 0 ? vec3(0.569, 0.706, 0.796) : i == 1 ? vec3(0.506, 0.678, 0.616) : vec3(0.275, 0.350, 0.415);
}
float piece(vec3 p, int i, vec3 at) {
  vec3 q = p - at;
  vec2 uv = vec2(q.x - field.x, field.y - q.y) / field.z;
  vec2 near = clamp(uv, 0.0, 1.0);
  float gap = length(uv - near) * field.z;
  if (gap > 0.0) return length(vec2(gap + 0.25, max(abs(q.z) - THICK, 0.0)));
  vec3 all = texture2D(shape, uv).rgb;
  float side = i == 0 ? all.r : i == 1 ? all.g : all.b;
  vec2 round = vec2(max(side + THICK, 0.0), abs(q.z) * FLAT);
  return (pow(dot(round * round, round), 1.0 / 3.0) - THICK) / FLAT;
}
float world(vec3 p) {
  float d = 1000.0;
  for (int i = 0; i < 3; i++) d = min(d, piece(p, i, pieces[i]));
  return d;
}`;

const SKY = `
vec3 sunAt() {
  return normalize(vec3(mix(0.34, 0.0, smoothstep(0.35, 1.0, sun)), -0.1 + 0.22 * sun, -1.0));
}
vec3 sky(vec3 d) {
  float y = max(d.y, 0.0);
  vec3 night = mix(vec3(0.15, 0.25, 0.32), vec3(0.025, 0.045, 0.065), pow(y, 0.45));
  vec3 high = mix(vec3(0.62, 0.74, 0.80), vec3(0.20, 0.34, 0.45), smoothstep(0.15, 0.8, y));
  vec3 dawn = mix(vec3(0.98, 0.74, 0.58), high, smoothstep(0.0, 0.32, y));
  vec3 c = mix(night, dawn, sun);
  float glare = max(dot(d, sunAt()), 0.0);
  c += vec3(1.0, 0.66, 0.42) * (pow(glare, 6.0) * 0.28 + pow(glare, 60.0) * 0.4) * sun;
  c += vec3(1.0, 0.9, 0.75) * smoothstep(0.9975, 0.9985, glare) * sun;
  if (sun < 0.9) {
    vec2 q = d.xy / (abs(d.z) + 0.35);
    float drift = cloud(vec2(q.x * 1.6 + time * 0.03, q.y * 0.5 - time * 0.02));
    float band = 1.0 - abs(q.y - 0.42 - 0.32 * sin(q.x * 1.5 + time * 0.07) - 0.2 * (drift - 0.5)) * 2.1;
    vec3 aurora = mix(vec3(0.30, 0.58, 0.48), vec3(0.28, 0.46, 0.66), noise(q * 1.4));
    c += aurora * pow(max(0.0, band), 2.0) * (0.35 + 0.75 * drift) * (1.0 - sun) * 0.75;
    vec2 s = d.xy / (abs(d.z) + 0.4) * 70.0;
    float star = hash(floor(s));
    if (star > 0.978 && (size.x > size.y || abs(gl_FragCoord.y / size.y - 0.76) > 0.15)) {
      float twinkle = 0.5 + 0.5 * sin(time * 1.5 + star * 600.0);
      c += vec3(0.9, 0.95, 1.0) * smoothstep(0.15, 0.0, length(fract(s) - 0.5)) * twinkle * (1.0 - sun) * (1.0 - sun) * smoothstep(0.02, 0.25, y);
    }
  }
  float x = atan(d.x, -d.z);
  float far = 0.05 + 0.13 * cloud(vec2(x * 3.0 + 4.0, 1.0));
  float close = 0.02 + 0.09 * cloud(vec2(x * 6.0 + 9.0, 3.0));
  vec3 haze = mix(vec3(0.13, 0.21, 0.27), vec3(0.80, 0.66, 0.60), sun);
  c = mix(c, mix(haze, c, 0.45), smoothstep(far + 0.004, far - 0.004, d.y));
  c = mix(c, haze * mix(0.62, 0.74, sun), smoothstep(close + 0.003, close - 0.003, d.y));
  return mix(c, mix(vec3(0.15, 0.24, 0.30), vec3(0.88, 0.73, 0.65), sun), 0.9 * exp(-y * 55.0));
}`;

const LIGHT = `
vec3 lampGlow(vec3 o, vec3 d, float limit) {
  vec3 sum = vec3(0.0);
  for (int i = 0; i < 9; i++) {
    vec3 v = agents[i] - o;
    float t = dot(v, d);
    if (t > 0.0 && t < limit) {
      float q = max(dot(v, v) - t * t, 0.0);
      sum += vec3(1.0, 0.78, 0.5) * (0.0011 / (q + 0.0006) + 0.0042 / (q + 0.12));
    }
  }
  return sum * lamps;
}
float edge, edgeAt;
float hit(vec3 o, vec3 d, int steps, float far) {
  edge = 1.0;
  vec3 q = o - vec3(0, 1.0 + reach * 0.4, 0);
  float b = dot(q, d), e = b * b - dot(q, q) + reach * reach;
  if (e < 0.0) return 99.0;
  float t = max(0.0, -b - sqrt(e)), end = min(far, -b + sqrt(e));
  for (int i = 0; i < 80; i++) {
    if (i >= steps || t > end) break;
    float s = world(o + d * t);
    if (s / t < edge) { edge = s / t; edgeAt = t; }
    if (s < 0.003 * (1.0 + t * 0.2)) return t;
    t += s * 0.92;
  }
  return 99.0;
}
float silk(vec2 p) {
  mat2 turn = mat2(0.8, 0.6, -0.6, 0.8);
  p = turn * p;
  return noise(p) * 0.5 + noise(turn * p * 2.3 + 3.7) * 0.3 + noise(turn * turn * p * 4.9 + 8.1) * 0.2;
}
vec3 faces(vec3 n) {
  vec3 w = n * n * n * n;
  return w / (w.x + w.y + w.z);
}
float grain(vec3 q, vec3 w) {
  return silk(q.yz) * w.x + silk(q.xz) * w.y + silk(q.xy) * w.z;
}
float dots(vec2 p, float soft) {
  p = mat2(0.8, 0.6, -0.6, 0.8) * p;
  vec2 id = floor(p);
  float r = hash(id + 3.1);
  float size = 0.05 + 0.17 * r * r;
  vec2 at = vec2(hash(id + 7.7), hash(id + 13.3)) * (1.0 - 2.0 * size) + size;
  return smoothstep(size + soft, size - soft, length(fract(p) - at)) * step(0.45, hash(id + 21.9));
}
float flecks(vec3 q, vec3 w, float soft) {
  return dots(q.yz, soft) * w.x + dots(q.xz, soft) * w.y + dots(q.xy, soft) * w.z;
}
vec3 stone(vec3 q, vec3 w, int i, float pixel, out float polish) {
  float shift = float(i) * 9.0;
  float cloudy = grain(q * 1.7 + shift, w), fine = grain(q * 26.0 + shift, w);
  float dark = flecks(q * 11.0 + shift, w, pixel * 11.0), pale = flecks(q * 17.0 + shift + 40.0, w, pixel * 17.0);
  polish = 0.85 + 0.3 * (fine - 0.5);
  vec3 c = tint(i) * (0.94 + 0.16 * (cloudy - 0.5) + 0.10 * fine);
  c = mix(c, c * 0.62, dark * 0.55);
  return mix(c, c * 1.25 + 0.10, pale * 0.5);
}
vec3 shade(vec3 p, vec3 d, bool detail) {
  vec2 e = vec2(1, -1) * 0.018;
  vec3 n = normalize(e.xyy * world(p + e.xyy) + e.yyx * world(p + e.yyx) + e.yxy * world(p + e.yxy) + e.xxx * world(p + e.xxx));
  float first = 1000.0, second = 1000.0;
  int own = 0;
  vec3 q = p;
  for (int i = 0; i < 3; i++) {
    float s = piece(p, i, pieces[i]);
    if (s < first) { second = first; first = s; own = i; q = p - pieces[i]; }
    else second = min(second, s);
  }
  vec3 w = faces(n);
  vec3 m = n, c = tint(own);
  float polish = 0.85;
  if (detail) {
    vec2 nudge = vec2(0.012, 0.0);
    float base = grain(q * 26.0, w);
    vec3 slope = vec3(grain((q + nudge.xyy) * 26.0, w), grain((q + nudge.yxy) * 26.0, w), grain((q + nudge.yyx) * 26.0, w)) - base;
    m = normalize(n - (slope - n * dot(slope, n)) * 0.11);
    c = stone(q, w, own, 1.3 * length(p - eye) / size.y, polish);
  }
  float open = clamp(world(p + n * 0.24) / 0.24, 0.0, 1.0);
  float wide = clamp(world(p + n * 0.6) / 0.6, 0.0, 1.0);
  float dim = (0.35 + 0.65 * open) * (0.6 + 0.4 * wide);
  vec3 key = normalize(vec3(-0.55, 0.8, 0.75));
  vec3 cool = mix(vec3(0.24, 0.30, 0.36), vec3(0.46, 0.50, 0.56), sun);
  vec3 bounce = mix(vec3(0.13, 0.18, 0.22), vec3(0.46, 0.34, 0.27), sun);
  vec3 lamp = mix(vec3(1.26, 1.27, 1.29), vec3(0.90, 0.83, 0.78), sun);
  float lit = max(dot(m, key) * 0.82 + 0.18, 0.0);
  vec3 light = mix(bounce, cool, 0.5 + 0.5 * m.y) * dim + lamp * lit * lit * (0.4 + 0.6 * open);
  light += vec3(1.25, 0.80, 0.52) * max(dot(m, sunAt()), 0.0) * sun;
  for (int i = 0; i < 9; i++) {
    vec3 v = agents[i] - p;
    float far = dot(v, v);
    light += vec3(1.0, 0.72, 0.42) * max(dot(m, v) / sqrt(far), 0.0) * 0.16 / (far + 0.15) * lamps;
  }
  c *= light;
  float rim = pow(1.0 - max(dot(n, -d), 0.0), 4.0);
  vec3 half1 = normalize(key - d), half2 = normalize(sunAt() - d);
  c += lamp * (pow(max(dot(m, half1), 0.0), 26.0) * 0.16 + pow(max(dot(n, half1), 0.0), 190.0) * 0.22) * polish * open;
  c += vec3(1.0, 0.72, 0.48) * pow(max(dot(m, half2), 0.0), 40.0) * 0.5 * sun * open;
  c += sky(reflect(d, n)) * (0.05 + 0.75 * rim) * polish * dim;
  if (detail) c += vec3(0.42, 0.60, 0.74) * pow(rim, 0.6) * (0.4 + 0.6 * wide) * 0.6 * (1.0 - sun);
  c += vec3(1.0, 0.64, 0.34) * exp(-second * 13.0) * seam;
  return c;
}`;

const FRAME = `
vec3 water(vec3 o, vec3 d, float t) {
  vec3 p = o + d * t;
  float a = 0.055 / (1.0 + t * 0.10);
  float across = (noise(p.xz * 2.2 + vec2(time * 0.35, time * 0.1)) - 0.5) * a + (noise(p.xz * 6.0 - time * 0.4) - 0.5) * a * 0.5;
  float along = (noise(p.xz * 2.2 + 9.0 - vec2(0, time * 0.3)) - 0.5) * a * 2.0;
  vec3 n = normalize(vec3(across, 1.0, along));
  vec3 r = reflect(d, n);
  r.y = abs(r.y) + 0.002;
  r = normalize(r);
  float back = t < 60.0 ? hit(p, r, 36, 14.0) : 99.0;
  vec3 seen = sky(r);
  float solid = back < 90.0 ? 1.0 : t < 60.0 ? clamp(1.0 - edge / 0.02, 0.0, 1.0) : 0.0;
  if (solid > 0.0) {
    vec3 at = p + r * (back < 90.0 ? back : edgeAt);
    float late = smoothstep(0.1, 0.35, sun);
    solid *= 1.0 - smoothstep(mix(0.35, -0.1, late), mix(2.1, 1.95, late), at.y);
    if (solid > 0.0) seen = mix(seen, shade(at, r, false) * (1.35 - 0.35 * sun), solid);
  }
  seen += lampGlow(p, r, back);
  float mirror = 0.42 + 0.58 * pow(1.0 - max(dot(-d, n), 0.0), 3.0);
  vec3 c = mix(mix(vec3(0.02, 0.045, 0.06), vec3(0.20, 0.29, 0.34), sun), seen, mirror);
  float mist = cloud(p.xz * 0.35 + vec2(time * 0.05, 0.0)) * smoothstep(3.0, 22.0, t);
  vec3 haze = mix(vec3(0.16, 0.26, 0.32), vec3(0.90, 0.75, 0.66), sun);
  return mix(c, haze, clamp(mist * 0.65 + 1.0 - exp(-t * 0.022), 0.0, 0.9));
}
void main() {
  vec2 u = (gl_FragCoord.xy * 2.0 - size) / size.y - shift;
  vec3 ahead = normalize(target - eye), right = normalize(cross(ahead, vec3(0, 1, 0))), up = cross(right, ahead);
  vec3 d = normalize(ahead * 1.75 + right * u.x + up * u.y);
  float pool = d.y < -0.001 ? -eye.y / d.y : 1000.0;
  float t = hit(eye, d, 80, min(pool, 60.0));
  float nearEdge = edge, nearAt = edgeAt, pixel = 1.6 / size.y;
  vec3 c;
  if (t < pool && t < 90.0) c = shade(eye + d * t, d, true);
  else if (pool < 1000.0) c = water(eye, d, pool);
  else c = sky(d);
  if (t > 90.0 && nearEdge < pixel && nearAt < pool) c = mix(shade(eye + d * nearAt, d, false), c, clamp(nearEdge / pixel, 0.0, 1.0));
  c += lampGlow(eye, d, min(t, pool));
  vec2 v = gl_FragCoord.xy / size - 0.5;
  c *= 1.0 - dot(v, v) * 0.55;
  c = c / (1.0 + max(c - 0.8, 0.0) * 0.5);
  c += (hash(gl_FragCoord.xy + fract(time)) - 0.5) * 0.022;
  gl_FragColor = vec4(c, 1.0);
}`;

export const FRAGMENT = `precision highp float;
uniform vec2 size, shift;
uniform float time, sun, lamps, seam, reach;
uniform vec3 eye, target, field;
uniform vec3 pieces[3], agents[9];
uniform sampler2D shape;
${NOISE}${MARK}${SKY}${LIGHT}${FRAME}`;

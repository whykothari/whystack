import { VERTEX, FRAGMENT } from "./launchshader.js";

const GRID = 192;
const BLOCK = 8;
const LINES = 360;
const AT_ONCE = 120;
const TALL = 3.5;
const FLOAT_ABOVE = 0.14;
const LAMPS = 9;

const APART = [-0.75, 1.0, -0.5, 1.55, 0.6, -1.3, -1.35, 0.1, 0.7];
const ONLY = (piece, y) => APART.map((v, i) => (i % 3 !== 1 ? v : Math.floor(i / 3) === piece ? y : -4.2));

const SHOTS = [
  { join: 1, sun: 0, far: 7.4, turn: 0.16, high: 1.5, at: [0, 1.7, 0], x: 0.7, y: 0.04, tall: [16.2, 0, -0.53], low: [19.6, 0, -0.76], spots: APART, lamps: 0.3, glow: 1.1, ring: 0 },
  { join: 0, sun: 0, far: 9.4, turn: -0.3, high: 1.9, at: [0, 2.1, 0], x: -0.58, y: 0, tall: [12, 0, -0.2], spots: APART, lamps: 0.5, glow: 0.5, ring: 0 },
  { join: 0, sun: 0, far: 5.2, turn: 0.22, high: 1.15, at: [-0.85, 1.1, -0.5], x: 0.6, y: 0, tall: [8, 0.11, -0.15], spots: ONLY(0, -1.42), lamps: 0.3, glow: 0.5, ring: 0 },
  { join: 0, sun: 0.04, far: 5.6, turn: -0.35, high: 1.2, at: [2.3, 1.55, -1.3], x: -0.6, y: 0, tall: [8.4, -0.09, -0.14], spots: ONLY(1, 0.05), lamps: 0.3, glow: 0.5, ring: 0 },
  { join: 0, sun: 0.08, far: 5.2, turn: 0.4, high: 1.1, at: [-2.1, 1.2, 0.7], x: 0.6, y: 0, tall: [7.6, 0.1, -0.12], spots: ONLY(2, 0.1), lamps: 0.3, glow: 0.5, ring: 0 },
  { join: 1, sun: 0.16, far: 7.4, turn: 0, high: 1.35, at: [0, 1.75, 0], x: 0, y: -0.31, tall: [9.9, 0, -0.2], spots: APART, lamps: 0.4, glow: 1, ring: 0 },
  { join: 1, sun: 0.22, far: 10.5, turn: 0.35, high: 1.9, at: [0, 1.7, 0], x: 0.5, y: 0.54, tall: [18.2, 0.1, 0.675], low: [21, 0.12, 0.775], spots: APART, lamps: 0.35, glow: 0.8, ring: 1 },
  { join: 1, sun: 0.32, far: 8.2, turn: 0.35, high: 1.2, at: [0, 1.7, 0], x: -0.58, y: 0, tall: [17.6, 0, -0.52], low: [21, 0, -0.735], spots: APART, lamps: 0.9, glow: 0.65, ring: 1 },
  { join: 1, sun: 0.42, far: 9.4, turn: -0.3, high: 1.8, at: [0, 1.7, 0], x: 0, y: 0.5, tall: [17, -0.11, 0.66], low: [19.5, -0.11, 0.7], spots: APART, lamps: 0.8, glow: 0.6, ring: 1 },
  { join: 1, sun: 0.55, far: 15.9, turn: -0.25, high: 1.5, at: [0, 1.7, 0], x: 0.76, y: 0.735, tall: [19.6, 0.07, 0.725], low: [25, 0.1, 0.81], spots: APART, lamps: 0.8, glow: 0.7, ring: 1 },
  { join: 1, sun: 0.7, far: 10, turn: -0.1, high: 1.2, at: [0, 1.7, 0], x: -0.72, y: 0.56, tall: [18.5, -0.12, 0.74], low: [29, -0.16, 0.85], spots: APART, lamps: 0.8, glow: 0.8, ring: 1 },
  { join: 1, sun: 0.85, far: 18, turn: -0.05, high: 2.4, at: [0, 1.7, 0], x: 1, y: 0.58, tall: [38, 0.285, 0.755], low: [38, 0.36, 0.87], spots: APART, lamps: 0, glow: 1.5, ring: 1 },
  { join: 1, sun: 0.93, far: 18, turn: 0.1, high: 2.4, at: [0, 1.7, 0], x: 1, y: 0.62, tall: [38, 0, 0.2], spots: APART, lamps: 0.3, glow: 1.3, ring: 1 },
  { join: 1, sun: 1, far: 10.5, turn: 0, high: 1, at: [0, 1.7, 0], x: 0, y: 0.61, tall: [13, 0, 0.55], spots: APART, lamps: 0.6, glow: 1, ring: 1 },
].map((shot) => ({ low: shot.tall, ...shot }));

const clamp = (x, low = 0, high = 1) => Math.min(high, Math.max(low, x));
const smooth = (x) => clamp(x) ** 2 * (3 - 2 * clamp(x));
const mix = (a, b, t) => a + (b - a) * t;

const nextFrame = () => new Promise((done) => requestAnimationFrame(done));
const nextTask = () => new Promise((done) => setTimeout(done));

function shotAt(place) {
  const from = SHOTS[Math.min(SHOTS.length - 1, Math.floor(place))];
  const to = SHOTS[Math.min(SHOTS.length - 1, Math.floor(place) + 1)];
  const t = place - Math.floor(place);
  return Object.fromEntries(Object.entries(from).map(([key, value]) =>
    [key, Array.isArray(value) ? value.map((v, i) => mix(v, to[key][i], t)) : mix(value, to[key], t)]));
}

async function outline(path) {
  const line = document.createElementNS("http://www.w3.org/2000/svg", "path");
  line.setAttribute("d", path);
  const length = line.getTotalLength();
  const points = [];
  for (let i = 0; i < LINES; i++) {
    if (i % AT_ONCE === 0) await nextTask();
    const { x, y } = line.getPointAtLength((i / LINES) * length);
    points.push({ x, y });
  }
  return points;
}

function edgesOf(points) {
  return points.map((a, i) => {
    const b = points[(i + 1) % points.length];
    const [dx, dy] = [b.x - a.x, b.y - a.y];
    return { x: a.x, y: a.y, dx, dy, size: dx * dx + dy * dy || 1 };
  });
}

function toEdge(e, x, y) {
  const t = clamp(((x - e.x) * e.dx + (y - e.y) * e.dy) / e.size);
  return (x - e.x - e.dx * t) ** 2 + (y - e.y - e.dy * t) ** 2;
}

function nearEdges(edges, x, y, reach) {
  const all = edges.map((e) => Math.sqrt(toEdge(e, x, y)));
  const limit = Math.min(...all) + 2 * reach;
  return edges.filter((_, i) => all[i] <= limit);
}

function distances(edges, inside, start, step) {
  const out = new Float32Array(GRID * GRID);
  for (let top = 0; top < GRID; top += BLOCK) {
    for (let left = 0; left < GRID; left += BLOCK) {
      const near = nearEdges(edges, start.x + (left + BLOCK / 2) * step, start.y + (top + BLOCK / 2) * step, BLOCK * step * Math.SQRT1_2);
      for (let row = top; row < top + BLOCK; row++) {
        for (let col = left; col < left + BLOCK; col++) {
          const x = start.x + (col + 0.5) * step;
          const y = start.y + (row + 0.5) * step;
          let best = Infinity;
          for (const edge of near) best = Math.min(best, toEdge(edge, x, y));
          best = Math.sqrt(best);
          const same = col > 0 && best > step * 2;
          const minus = same ? out[row * GRID + col - 1] < 0 : inside(x, y);
          out[row * GRID + col] = minus ? -best : best;
        }
      }
    }
  }
  return out;
}

function soften(grid) {
  const before = grid.slice();
  const row = GRID * 4;
  for (let i = row + 4; i < grid.length - row - 4; i++) {
    const inside = clamp(-before[i] / 0.12);
    if (inside > 0) grid[i] = mix(before[i], (before[i - 4] + before[i + 4] + before[i - row] + before[i + row]) / 4, inside);
  }
}

async function markShape() {
  const text = await fetch("icons/mark-dark.svg").then((response) => response.text());
  const paths = [...new DOMParser().parseFromString(text, "image/svg+xml").querySelectorAll("path")].map((path) => path.getAttribute("d"));
  const outlines = [];
  for (const path of paths) outlines.push(await outline(path));
  const all = outlines.flat();
  const [left, right] = [Math.min(...all.map((p) => p.x)), Math.max(...all.map((p) => p.x))];
  const [top, bottom] = [Math.min(...all.map((p) => p.y)), Math.max(...all.map((p) => p.y))];
  const scale = TALL / (bottom - top);
  const pad = 0.3 / scale;
  const wide = Math.max(right - left, bottom - top) + pad * 2;
  const start = { x: (left + right - wide) / 2, y: (top + bottom - wide) / 2 };
  const pen = document.createElement("canvas").getContext("2d");
  const grid = new Float32Array(GRID * GRID * 4);
  paths.forEach((path, piece) => {
    const area = new Path2D(path);
    const far = distances(edgesOf(outlines[piece]), (x, y) => pen.isPointInPath(area, x, y), start, wide / GRID);
    far.forEach((v, i) => (grid[i * 4 + piece] = v * scale));
  });
  for (let pass = 0; pass < 16; pass++) soften(grid);
  return { grid, field: [(-wide / 2) * scale, FLOAT_ABOVE + (bottom - start.y) * scale, wide * scale] };
}

async function program(gl) {
  const made = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(made, shader);
  }
  gl.linkProgram(made);
  const parallel = gl.getExtension("KHR_parallel_shader_compile");
  while (parallel && !gl.getProgramParameter(made, parallel.COMPLETION_STATUS_KHR)) await nextFrame();
  if (!gl.getProgramParameter(made, gl.LINK_STATUS)) {
    throw new Error(gl.getAttachedShaders(made).map((shader) => gl.getShaderInfoLog(shader)).join("\n") || gl.getProgramInfoLog(made));
  }
  gl.useProgram(made);
  return made;
}

function loadGrid(gl, grid) {
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, GRID, GRID, 0, gl.RGBA, gl.FLOAT, grid);
  for (const [key, value] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) {
    gl.texParameteri(gl.TEXTURE_2D, key, value);
  }
}

function piecesAt(join, spots, time, spread) {
  return [0, 1, 2].flatMap((i) => {
    const [x, y, z] = spots.slice(i * 3, i * 3 + 3);
    const away = 1 - smooth(join * 1.3 - i * 0.15);
    return [x * spread * away, (y + 0.1 * Math.sin(time * 0.7 + i * 1.9)) * away, z * away];
  });
}

function lampsAt(ring, time, narrow, spread) {
  return Array.from({ length: LAMPS }, (_, i) => {
    const angle = (i / LAMPS) * Math.PI * 2 + time * 0.16;
    const wide = narrow ? 2.15 : 2.7;
    const around = [Math.cos(angle) * wide, 1.7 + 0.45 * Math.sin(angle * 2 + time * 0.4), Math.sin(angle) * wide];
    const loose = [Math.sin(i * 2.4 + time * 0.13) * 3.6 * spread, 1.5 + 1.7 * Math.sin(i * 1.7 + time * 0.21), Math.cos(i * 3.1 + time * 0.11) * 2.4];
    return around.map((v, axis) => Math.max(axis === 1 ? 0.14 : -9, mix(loose[axis], v, ring)));
  }).flat();
}

export async function startFilm(canvas, { place, still, flat }) {
  const gl = canvas.getContext("webgl2", { antialias: false, powerPreference: "high-performance" });
  if (!gl) return flat();
  await nextFrame();
  await nextFrame();
  const { grid, field } = await markShape();
  const made = await program(gl);
  loadGrid(gl, grid);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(gl.getAttribLocation(made, "a"), 2, gl.FLOAT, false, 0, 0);
  const at = (name) => gl.getUniformLocation(made, name);
  const slots = Object.fromEntries(["size", "shift", "time", "sun", "lamps", "seam", "reach", "eye", "target", "field", "pieces", "agents"].map((name) => [name, at(name)]));
  gl.uniform3fv(slots.field, field);

  const phone = matchMedia("(max-width: 760px)").matches;
  let sharp = Math.min(devicePixelRatio || 1, phone ? 2 : 1.5);
  const best = sharp;
  let limit = sharp;
  let shown = place();
  let view = innerHeight;
  let last = 0;
  let spent = 0;
  let frames = 0;
  let warm = false;
  let slowest = 0;
  let capped = false;
  let drawn = "";
  const pointer = { x: 0, y: 0, toX: 0, toY: 0 };
  addEventListener("pointermove", (event) => {
    pointer.toX = event.clientX / innerWidth - 0.5;
    pointer.toY = event.clientY / innerHeight - 0.5;
  });

  function fit(passed) {
    if (passed < 500) {
      spent += passed;
      frames++;
    }
    if (frames === 40) {
      const pace = spent / 40;
      if (warm && pace > 30 && !capped) {
        if (sharp > 0.9) {
          limit = sharp * 0.95;
          sharp = slowest ? sharp * 0.85 : 0.9;
          slowest = Math.max(slowest, pace);
        } else if (pace > slowest * 0.85) {
          capped = true;
          limit = sharp = best;
        }
      } else if (warm && pace < 19) {
        limit = Math.min(best, limit * 1.04);
        sharp = Math.min(limit, sharp * 1.08);
      }
      warm = true;
      spent = frames = 0;
    }
    const width = Math.round(canvas.clientWidth * sharp);
    const height = Math.round(canvas.clientHeight * sharp);
    if (canvas.width === width && canvas.height === height) return;
    canvas.width = width;
    canvas.height = height;
    gl.viewport(0, 0, width, height);
  }

  function draw(time) {
    const ratio = canvas.width / canvas.height;
    const narrow = ratio < 0.9;
    const spread = clamp(ratio * 1.15, 0.5, 1);
    const shot = shotAt(shown);
    const join = shot.join;
    const seen = view / canvas.clientHeight;
    const short = clamp((844 - view) / 180, 0, 1);
    const [far, x, y] = narrow
      ? [mix(shot.tall[0], shot.low[0], short) / seen, mix(shot.tall[1], shot.low[1], short) * seen, 1 - (1 - mix(shot.tall[2], shot.low[2], short)) * seen]
      : [shot.far, shot.x * Math.min(1, ratio / 1.6), shot.y];
    const turn = shot.turn + pointer.x * 0.16;
    const flash = Math.exp(-(((join - 0.97) / 0.05) ** 2)) * (join < 1 ? 1 : 0);
    gl.uniform2f(slots.size, canvas.width, canvas.height);
    gl.uniform2f(slots.shift, x, y);
    gl.uniform1f(slots.time, time);
    gl.uniform1f(slots.sun, shot.sun);
    gl.uniform1f(slots.lamps, shot.lamps);
    gl.uniform1f(slots.seam, smooth(join * 4 - 3) * shot.glow * (0.7 + 0.12 * Math.sin(time * 0.9) + shot.sun * 0.4) + flash * 1.4);
    gl.uniform1f(slots.reach, mix(4.4, 2.35, smooth(join * 2 - 1)));
    gl.uniform3f(slots.eye, shot.at[0] * (narrow ? spread : 1) + Math.sin(turn) * far, Math.max(0.35, shot.high - pointer.y * 0.5 + 0.12 * Math.sin(time * 0.25)), shot.at[2] + Math.cos(turn) * far);
    gl.uniform3f(slots.target, shot.at[0] * (narrow ? spread : 1), shot.at[1], shot.at[2]);
    gl.uniform3fv(slots.pieces, piecesAt(join, shot.spots, time, spread));
    gl.uniform3fv(slots.agents, lampsAt(shot.ring, time, narrow, spread));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  function frame(now) {
    if (gl.isContextLost()) {
      canvas.classList.remove("on");
      return flat();
    }
    requestAnimationFrame(frame);
    const passed = Math.min(500, now - last);
    last = now;
    const goal = place();
    if (still) {
      const key = `${goal} ${innerWidth} ${innerHeight}`;
      if (key === drawn) return;
      drawn = key;
      shown = goal;
      view = innerHeight;
      fit(0);
      return draw(8);
    }
    fit(passed);
    shown = mix(shown, goal, 1 - Math.exp(-passed / 260));
    view = mix(view, innerHeight, 1 - Math.exp(-passed / 260));
    pointer.x = mix(pointer.x, pointer.toX, 0.05);
    pointer.y = mix(pointer.y, pointer.toY, 0.05);
    draw(now / 1000);
  }
  requestAnimationFrame(frame);
  canvas.classList.add("on");
}

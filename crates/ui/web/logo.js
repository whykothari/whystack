import { el } from "./dom.js";
import { awake, program, still } from "./sky.js";

const SIZE = 144;
const GRID = 96;
const DRAWN = 200;
const FRAME = 30;
const REST = [-0.42, 0.24];
const VERTEX = `#version 300 es
in vec2 a; void main() { gl_Position = vec4(a, 0.0, 1.0); }`;
const FRAGMENT = `#version 300 es
precision highp float;
uniform sampler2D shape; uniform mat3 turn; uniform float size; out vec4 color;
float hash(vec3 p){p=fract(p*vec3(12.34,45.21,78.9));p+=dot(p,p.yzx+34.3);return fract((p.x+p.y)*p.z);}
float noise(vec3 p){vec3 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
 return mix(mix(mix(hash(i),hash(i+vec3(1,0,0)),f.x),mix(hash(i+vec3(0,1,0)),hash(i+vec3(1,1,0)),f.x),f.y),mix(mix(hash(i+vec3(0,0,1)),hash(i+vec3(1,0,1)),f.x),mix(hash(i+vec3(0,1,1)),hash(i+vec3(1,1,1)),f.x),f.y),f.z);}
vec3 sides(vec3 p){vec2 uv=vec2(p.x,-p.y)/3.8+.5,near=clamp(uv,0.,1.);
 vec3 s=texture(shape,near).rgb+length(uv-near)*3.8;
 vec3 r=max(s+.5,0.);float z=abs(p.z)*1.15;
 return (pow(r*r*r+z*z*z,vec3(1./3.))-.5)/1.15;}
float world(vec3 p){vec3 s=sides(p);return min(s.x,min(s.y,s.z));}
vec4 look(vec2 u){
 vec3 o=turn*vec3(u*2.02,3.4),d=turn*vec3(0,0,-1);float t=0.,s=1.;
 for(int i=0;i<54;i++){s=world(o+d*t);if(s<.004||t>7.)break;t+=s*.9;}
 if(s>.03)return vec4(0);
 vec3 p=o+d*t;vec2 e=vec2(1,-1)*.02;
 vec3 n=normalize(e.xyy*world(p+e.xyy)+e.yyx*world(p+e.yyx)+e.yxy*world(p+e.yxy)+e.xxx*world(p+e.xxx));
 vec3 w=sides(p),c=w.x<w.y&&w.x<w.z?vec3(.44,.60,.72):w.y<w.z?vec3(.37,.59,.50):vec3(.26,.35,.43);
 float g=noise(p*9.)*.6+noise(p*24.)*.4;c*=.88+.26*g;
 vec3 v=-d,l=normalize(turn*vec3(-.55,.85,.8)),b=normalize(turn*vec3(.8,-.3,.35));
 float open=clamp(world(p+n*.3)/.3,0.,1.),lit=max(dot(n,l),0.);
 vec3 q=c*(.34+.2*(n.y*.5+.5)+lit*.9*(.45+.55*open)+max(dot(n,b),0.)*vec3(.34,.22,.14));
 q*=.5+.5*open;
 q+=pow(max(dot(n,normalize(l+v)),0.),30.)*.24*open;
 q+=vec3(.75,.88,1.)*pow(1.-max(dot(n,v),0.),3.)*.2*open;
 return vec4(min(q,1.),1.);}
void main(){vec4 a=vec4(0);
 for(int i=0;i<4;i++){vec2 k=vec2(i&1,i>>1)*.5-.25;a+=look((gl_FragCoord.xy+k)*2./size-1.);}
 color=a*.25;}`;

const canvas = el("canvas", { className: "brand-mark", width: SIZE, height: SIZE, ariaHidden: "true" });
const pointer = { x: 0, y: 0 };
const eased = { x: 0, y: 0 };
let gl = null;
let at = null;
let started = false;
let moving = false;
let running = false;
let last = 0;

function edge(area) {
  const pen = el("canvas", { width: DRAWN, height: DRAWN }).getContext("2d", { willReadFrequently: true });
  pen.scale(DRAWN / 640, DRAWN / 640);
  pen.fill(area);
  const seen = pen.getImageData(0, 0, DRAWN, DRAWN).data;
  const alpha = (x, y) => seen[(y * DRAWN + x) * 4 + 3] / 255 - 0.5;
  const dots = [];
  for (let y = 0; y < DRAWN - 1; y++) {
    for (let x = 0; x < DRAWN - 1; x++) {
      const [here, right, below] = [alpha(x, y), alpha(x + 1, y), alpha(x, y + 1)];
      if (here * right < 0) dots.push(x + 0.5 + here / (here - right), y + 0.5);
      if (here * below < 0) dots.push(x + 0.5, y + 0.5 + here / (here - below));
    }
  }
  return { dots: Float32Array.from(dots, (n) => (n * 640) / DRAWN), inside: (x, y) => pen.isPointInPath(area, (x * DRAWN) / 640, (y * DRAWN) / 640) };
}

function distances(paths) {
  const grid = new Float32Array(GRID * GRID * 4);
  paths.forEach((path, k) => {
    const { dots, inside } = edge(new Path2D(path.getAttribute("d")));
    for (let j = 0; j < GRID; j++) {
      for (let i = 0; i < GRID; i++) {
        const [x, y] = [((i + 0.5) / GRID) * 640, ((j + 0.5) / GRID) * 640];
        let near = Infinity;
        for (let n = 0; n < dots.length; n += 2) near = Math.min(near, (dots[n] - x) ** 2 + (dots[n + 1] - y) ** 2);
        grid[(j * GRID + i) * 4 + k] = (Math.sqrt(near) / 320) * 1.9 * (inside(x, y) ? -1 : 1);
      }
    }
  });
  return grid;
}

async function start() {
  const text = await fetch("icons/mark.svg").then((answer) => answer.text());
  const paths = [...new DOMParser().parseFromString(text, "image/svg+xml").querySelectorAll("path")];
  const found = canvas.getContext("webgl2", { antialias: false, premultipliedAlpha: true });
  at = found && await program(found, VERTEX, FRAGMENT);
  if (!at) return;
  found.bindTexture(found.TEXTURE_2D, found.createTexture());
  found.texImage2D(found.TEXTURE_2D, 0, found.RGBA16F, GRID, GRID, 0, found.RGBA, found.FLOAT, distances(paths));
  for (const side of [found.TEXTURE_WRAP_S, found.TEXTURE_WRAP_T]) found.texParameteri(found.TEXTURE_2D, side, found.CLAMP_TO_EDGE);
  for (const size of [found.TEXTURE_MIN_FILTER, found.TEXTURE_MAG_FILTER]) found.texParameteri(found.TEXTURE_2D, size, found.LINEAR);
  found.uniform1f(at("size"), SIZE);
  found.viewport(0, 0, SIZE, SIZE);
  canvas.addEventListener("webglcontextlost", () => {
    gl = null;
    canvas.remove();
  });
  addEventListener("pointermove", (event) => {
    pointer.x = (event.clientX / innerWidth) * -2 + 1;
    pointer.y = (event.clientY / innerHeight) * 1.4 - 0.4;
  }, { passive: true });
  gl = found;
  document.querySelector(".brand").prepend(canvas);
}

function paint(yaw, pitch) {
  const [a, b, c, d] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
  gl.uniformMatrix3fv(at("turn"), false, [a, 0, -b, b * d, c, a * d, b * c, -d, a * c]);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
}

function frame(ms) {
  running = moving && Boolean(gl);
  if (!running) return gl && paint(...REST);
  requestAnimationFrame(frame);
  if (last && (!awake() || ms - last < FRAME)) return;
  last = ms;
  if (still.matches) return paint(...REST);
  const s = ms / 1000;
  eased.x += (pointer.x - eased.x) * 0.08;
  eased.y += (pointer.y - eased.y) * 0.08;
  paint(Math.sin(s * 0.7) * 0.34 + eased.x * 0.55, 0.16 + Math.sin(s * 0.5) * 0.1 + eased.y * 0.35);
}

export async function setLogo(on) {
  moving = on;
  if (!started) {
    started = true;
    await start().catch(() => {});
  }
  if (running || !gl) return;
  last = 0;
  running = moving;
  if (moving) requestAnimationFrame(frame);
  else requestAnimationFrame(() => paint(...REST));
}

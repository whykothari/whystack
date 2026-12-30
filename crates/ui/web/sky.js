import { el } from "./dom.js";

const LOOKS = {
  dawn: { top: "3f7ca3", low: "ffb98a", sun: "fff0d2", far: "8fa6b8", near: "1b3a48", at: [0.3, 0.3], stars: 0, aurora: 0, seed: 3.1, rough: 0.55, snow: 0.25 },
  night: { top: "050d15", low: "1d4a55", sun: "cfe6ea", far: "1b3b48", near: "050f16", at: [0.52, 0.5], stars: 1, aurora: 1, seed: 21.7, rough: 1.15, snow: 0.5 },
  day: { top: "2f77a3", low: "bfe0e4", sun: "fffbe8", far: "7fb0bb", near: "15574f", at: [0.36, 0.5], stars: 0, aurora: 0, seed: 47.3, rough: 0.8, snow: 0.9 },
  gold: { top: "39407a", low: "ff9a5c", sun: "ffb884", far: "a0647c", near: "1b2138", at: [0.2, 0.25], stars: 0.35, aurora: 0, seed: 68.9, rough: 0.7, snow: 0 },
};
const COLORS = { top: "top", low: "low", sunc: "sun", far: "far", near: "near" };
const THUMBS = ["dawn", "night", "day"];
const FRAME = 30;
const SLOW = 24;

const NOISE = `precision highp float;
uniform vec2 res; uniform float time; uniform vec3 top, low, sunc, far, near;
uniform float seed, level; uniform vec2 at; uniform vec4 fx; uniform sampler2D hills;
float h1(float n){return fract(sin(n*127.1)*43758.5453);}
float h2(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float n1(float x){float i=floor(x),f=fract(x);f=f*f*(3.-2.*f);return mix(h1(i),h1(i+1.),f);}
float n2(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h2(i),h2(i+vec2(1,0)),f.x),mix(h2(i+vec2(0,1)),h2(i+vec2(1,1)),f.x),f.y);}
float zoom(){return res.x<res.y?.62:1.;}
`;
const HILLS = `${NOISE}
float crest(float x,float s){float a=.5,v=0.;for(int i=0;i<6;i++){float n=n1(x+s);v+=a*mix(n,1.-abs(2.*n-1.),clamp(fx.x-.3,0.,1.));x=x*2.03+11.3;a*=.48;}return v;}
float vein(vec2 p){float a=.55,v=0.;for(int i=0;i<4;i++){v+=a*(1.-abs(2.*n2(p)-1.));p=p*2.07+5.3;a*=.5;}return v;}
float ridge(float x,float i){float f=1.1+i*.45;return crest(x*f,seed+i*17.);}
void main(){
 vec2 p=vec2((gl_FragCoord.x/res.x-.5)*res.x/res.y,gl_FragCoord.y/res.y)*zoom();
 if(res.x<res.y)p.x+=.12;
 vec4 c=vec4(0.);
 for(int k=0;k<4;k++){float i=float(k),t=i/3.;
  float lift=(.50-.125*i)*mix(.66,1.,fx.x);
  float y=ridge(p.x,i)*lift;
  if(k==3)y=mix(-.03,y-.035,smoothstep(.05,.75,abs(p.x-.16)));
  float body=smoothstep(.0016,-.0016,p.y-y);
  if(body>0.){
   vec3 m=mix(far,near,t);
   float s=ridge(p.x+.012,i)*lift-ridge(p.x-.012,i)*lift;
   float side=clamp((at.x-p.x)*5.,-1.,1.);vec2 k2=vec2(p.x*(7.+i*2.)+i*5.,(y-p.y)*(9.+i*2.)-p.x*3.);float tex=vein(k2),rel=tex-vein(k2+vec2(.13*side,-.09));
   float lit=clamp(.5+s*17.*side,0.,1.);
   m=mix(m,mix(m,sunc,.34),lit*(1.-t*.55)*(.45+.55*tex));
   m*=clamp(.92+rel*2.3,.45,1.6);m=mix(m,sunc,clamp(rel*1.1,0.,.3)*(1.-t*.6)*(1.-.6*fx.y));
   float cap=smoothstep(.07,.03,y-p.y-.12*(tex-.45))*smoothstep(.16,.26,y);
   m=mix(m,mix(vec3(.94,.97,.98),sunc,.3)*mix(.42,1.,1.-fx.y),cap*fx.w*(.35+.65*lit)*(1.-t));
   m=mix(m,mix(low,far,.25),smoothstep(.17,.0,p.y)*(.72-.6*t));
   c=mix(c,vec4(clamp(m,0.,1.),1.),body);}}
 gl_FragColor=c;}`;
const SKY = `${NOISE}
float f2(vec2 p){return n2(p)*.55+n2(p*2.1+7.)*.3+n2(p*4.3+3.)*.15;}
vec3 air(vec2 p){
 float y=max(p.y,0.);
 vec3 c=mix(low,top,pow(clamp(y*1.62,0.,1.),.85));
 float d=distance(p,at);
 c+=sunc*(exp(-d*5.)*.34+exp(-d*17.)*.4)*(1.-.55*fx.y);
 vec3 disc=max(min(c,vec3(1.)),mix(sunc,vec3(1.,.95,.88),.5))+.04;disc.g=min(disc.g,mix(sunc.g,1.,.4));
 c=mix(c,disc,smoothstep(.053,.046,d));
 float cl=smoothstep(.5,.86,f2(vec2(p.x*1.6+time*.008,p.y*6.5+3.)));
 c=mix(c,mix(sunc,low,.45),cl*.42*smoothstep(.04,.22,y)*(1.-.75*fx.y));
 vec2 g=p*150.;float r=h2(floor(g));
 c+=vec3(.9,.95,1.)*step(.982,r)*smoothstep(.34,.04,length(fract(g)-.5))*fx.y*smoothstep(.22,.55,y)*(.55+.45*sin(time*1.4+r*400.));
 if(fx.z>.01){float w=f2(vec2(p.x*1.9+time*.035,y*.7));
  float b=1.-abs(y-.34-.13*sin(p.x*2.1+time*.08)-.16*(w-.5))*4.6;
  float rays=.55+.45*n1(p.x*26.+w*5.+time*.16);
  c+=mix(vec3(.36,.8,.62),vec3(.34,.52,.86),smoothstep(.28,.55,y))*pow(max(b,0.),1.7)*rays*fx.z*.62;}
 return c;}
void main(){
 vec2 q=gl_FragCoord.xy/res;float asp=res.x/res.y,turned=asp<1.?.12:0.;
 vec2 p=vec2((q.x-.5)*asp,q.y-level)*zoom();p.x+=turned;
 vec2 r=p;float dep=max(-p.y,0.),w=0.,w2=0.;
 if(p.y<0.){float z=.035/(dep+.02);
  w=n2(vec2(p.x*9.*z+time*.12,z*42.+time*.7))-.5;w2=n2(vec2(p.x*34.*z-time*.2,z*150.-time*.9))-.5;
  r=vec2(p.x+(w*.6+w2*.3)*.05*(.3+dep*2.5),max(dep*.92+(w+w2*.6)*.035*(.25+dep*3.),.001));}
 vec4 hill=texture2D(hills,vec2((r.x-turned)/(asp*zoom())+.5,r.y/zoom()));
 vec3 c=air(r)*(1.-hill.a)+hill.rgb;
 if(p.y<0.){
  c=mix(c*mix(vec3(.82,.9,.94),vec3(1.),fx.y*.4),near,clamp(.1+dep*1.35,0.,.86));
  float gl=exp(-pow((p.x-at.x)*(5.-dep*5.),2.))*smoothstep(.0,.55,w2+w*.7)*smoothstep(.45,.0,dep);
  c+=sunc*gl*.75;}
 c=clamp(c,0.,1.);c=mix(c,c*c*(3.-2.*c),.28);
 c+=(h2(gl_FragCoord.xy+fract(time)*7.)-.5)*.012;
 gl_FragColor=vec4(c,1.);}`;
const VERTEX = "attribute vec2 a; void main() { gl_Position = vec4(a, 0.0, 1.0); }";

export const still = matchMedia("(prefers-reduced-motion: reduce)");
export const awake = () => !document.hidden && document.hasFocus() && !still.matches;

export async function program(gl, vertex, fragment) {
  const made = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(kind);
    gl.shaderSource(shader, text);
    gl.compileShader(shader);
    gl.attachShader(made, shader);
  }
  gl.bindAttribLocation(made, 0, "a");
  gl.linkProgram(made);
  const quiet = gl.getExtension("KHR_parallel_shader_compile");
  while (quiet && !gl.isContextLost() && !gl.getProgramParameter(made, quiet.COMPLETION_STATUS_KHR)) await new Promise((done) => setTimeout(done, 40));
  if (!gl.getProgramParameter(made, gl.LINK_STATUS)) return null;
  gl.useProgram(made);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  const places = new Map();
  const at = (name) => {
    if (!places.has(name)) places.set(name, gl.getUniformLocation(made, name));
    return places.get(name);
  };
  return Object.assign(at, { use: () => gl.useProgram(made) });
}

const rgb = (hex) => [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

function lookNow() {
  const hour = new Date().getHours();
  if (hour < 5 || hour >= 20) return "night";
  return hour < 11 ? "dawn" : hour < 17 ? "day" : "gold";
}

let canvas = null;
let gl = null;
let sky = null;
let hills = null;
let target = null;
let baked = "";
let sharp = 1;
let turns = 0;
let last = 0;
let moving = false;
let running = false;
let ready = false;
const waiting = [];
const pictures = new Map();

function send(at, name, time, width, height) {
  const look = LOOKS[name];
  at.use();
  gl.uniform2f(at("res"), width, height);
  gl.uniform1f(at("time"), time);
  for (const [place, key] of Object.entries(COLORS)) gl.uniform3f(at(place), ...rgb(look[key]));
  gl.uniform1f(at("seed"), look.seed);
  gl.uniform1f(at("level"), width < height ? 0.42 : 0.34);
  gl.uniform2f(at("at"), ...look.at);
  gl.uniform4f(at("fx"), look.rough, look.stars, look.aurora, look.snow);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
}

function bake(name, width, height) {
  const key = `${name} ${width} ${height}`;
  if (key === baked) return;
  baked = key;
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  gl.bindFramebuffer(gl.FRAMEBUFFER, target);
  send(hills, name, 0, width, height);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
}

function paint(name, time, width, height) {
  if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, { width, height });
  gl.viewport(0, 0, width, height);
  bake(name, width, height);
  send(sky, name, time, width, height);
}

function fillThumb([to, name]) {
  if (!pictures.has(name)) {
    const picture = el("canvas", { width: to.width, height: to.height });
    paint(name, 20, to.width, to.height);
    picture.getContext("2d").drawImage(canvas, 0, 0);
    pictures.set(name, picture);
    last = 0;
  }
  to.getContext("2d").drawImage(pictures.get(name), 0, 0);
}

export function thumb(place) {
  const to = el("canvas", { width: 400, height: 160, ariaHidden: "true" });
  const job = [to, THUMBS[place % THUMBS.length]];
  if (!ready) waiting.push(job);
  else if (gl) fillThumb(job);
  return to;
}

function draw(ms) {
  if (!gl) return;
  const ratio = Math.min(devicePixelRatio || 1, 1.25) * sharp;
  const width = Math.round(canvas.clientWidth * ratio);
  const height = Math.round(canvas.clientHeight * ratio);
  if (!width || !height) return;
  const timed = ++turns % 60 === 10;
  const start = performance.now();
  paint(lookNow(), still.matches ? 20 : ms / 1000, width, height);
  if (!timed) return;
  gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
  if (performance.now() - start > SLOW && sharp > 0.5) sharp *= 0.8;
}

function frame(ms) {
  running = moving && Boolean(gl);
  if (!running) return draw(ms);
  requestAnimationFrame(frame);
  if (last && (!awake() || ms - last < FRAME)) return;
  last = ms;
  draw(ms);
}

function redraw() {
  last = 0;
  if (gl && !running) requestAnimationFrame(draw);
}

function prepare() {
  target = gl.createFramebuffer();
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, side, gl.CLAMP_TO_EDGE);
  for (const size of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, size, gl.LINEAR);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  gl.bindFramebuffer(gl.FRAMEBUFFER, target);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, gl.getParameter(gl.TEXTURE_BINDING_2D), 0);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
}

async function start() {
  canvas = el("canvas", { className: "sky", ariaHidden: "true" });
  document.querySelector(".app").prepend(canvas);
  const found = canvas.getContext("webgl", { antialias: false });
  if (found) [sky, hills] = await Promise.all([program(found, VERTEX, SKY), program(found, VERTEX, HILLS)]);
  gl = sky && hills ? found : null;
  if (gl) prepare();
  ready = true;
  const jobs = waiting.splice(0);
  if (gl) jobs.forEach(fillThumb);
  canvas.classList.toggle("on", Boolean(gl));
  canvas.addEventListener("webglcontextlost", () => {
    gl = null;
    canvas.remove();
  });
  addEventListener("resize", redraw);
  addEventListener("focus", redraw);
}

export async function setScene(on) {
  moving = on;
  if (!canvas) await start();
  if (running || !gl) return;
  running = moving;
  if (moving) requestAnimationFrame(frame);
  else redraw();
}

// The wallpaper: sheets of paper folded over each other. One fragment shader, used live behind the
// hero and the end of the page and, as still frames, for the pictures in site/media (tools/media.mjs).

const VERTEX = `#version 300 es
in vec2 p;void main(){gl_Position=vec4(p,0,1);}`;

const FRAGMENT = `#version 300 es
precision highp float;
out vec4 color;
uniform vec2 size;
uniform float shape, folds, angle, voice;
uniform vec3 dark, light;
float grain(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float sheets(vec2 p){
  vec2 d=vec2(cos(angle),sin(angle));
  float u=dot(p,d),v=dot(p,vec2(-d.y,d.x));
  return u*folds+(1.1+voice)*sin(v*1.5+shape+u*.7)+.45*sin(v*2.7+shape*2.3-u*1.1);
}
float shade(float w,float v){
  float i=floor(w),f=w-i,near=1.-f,along=.5+.5*sin(v*1.3+i*1.7+shape);
  float l=.12+.62*smoothstep(1.,0.,f)*mix(.55,1.,along)+.34*pow(near,2.2)*along;
  return l*(1.-.55*smoothstep(.72,1.,f))+.1*exp(-f*70.);
}
void main(){
  vec2 p=gl_FragCoord.xy/size.y;
  float v=dot(p,vec2(-sin(angle),cos(angle))),w=sheets(p),px=length(vec2(dFdx(w),dFdy(w)));
  // The edge of a sheet, one pixel soft.
  float f=fract(w),l=mix(shade(floor(w)-.0001,v),shade(w,v),smoothstep(0.,px*1.4,f));
  color=vec4(mix(dark,light,clamp(l,0.,1.))+(grain(gl_FragCoord.xy)-.5)*.012,1.);
}`;

export interface Folds {
  /** Where in its movement the wallpaper is; a still is one value of it. */
  shape: number;
  folds: number;
  /** Radians. */
  angle: number;
  dark: number;
  light: number;
}

/** The scenes of the page. */
export const SCENES = {
  say: { shape: 1.3, folds: 2.2, angle: 0.9, dark: 0.02, light: 0.4 },
  hero: { shape: 1.3, folds: 2.2, angle: 0.9, dark: 0.74, light: 1 },
  clipboard: { shape: 0.4, folds: 3.4, angle: 0.7, dark: 0, light: 0.44 },
  shots: { shape: 5.5, folds: 1.7, angle: 1.2, dark: 0.42, light: 0.95 },
  end: { shape: 3.1, folds: 2.4, angle: 2.4, dark: 0, light: 0.42 },
} satisfies Record<string, Folds>;

/** Draws into `canvas` at its current size; `null` when there is no WebGL. */
export function painter(canvas: HTMLCanvasElement, scene: Folds): ((shape: number, voice: number) => void) | null {
  const gl = canvas.getContext("webgl2", { antialias: false, alpha: false, preserveDrawingBuffer: true });
  if (!gl) return null;
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const p = gl.getAttribLocation(program, "p");
  gl.enableVertexAttribArray(p);
  gl.vertexAttribPointer(p, 2, gl.FLOAT, false, 0, 0);
  const at = (name: string) => gl.getUniformLocation(program, name);
  const [size, shapeAt, voiceAt] = [at("size"), at("shape"), at("voice")];
  gl.uniform1f(at("folds"), scene.folds);
  gl.uniform1f(at("angle"), scene.angle);
  gl.uniform3f(at("dark"), scene.dark, scene.dark, scene.dark);
  gl.uniform3f(at("light"), scene.light, scene.light, scene.light);
  return (shape, voice) => {
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(size, canvas.width, canvas.height);
    gl.uniform1f(shapeAt, shape);
    gl.uniform1f(voiceAt, voice);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}

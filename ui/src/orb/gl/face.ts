/**
 * The face's own layer: a small square WebGL2 canvas above the Orb's body, so
 * the eyes of light are never behind the dots. One quad; every shape is a signed
 * distance in radii of the core ring, so it is sharp at any size.
 */

import type { FaceFrame } from '../face/face';
import { createProgram, createVertexArray, uniformLocations } from './program';

/** The canvas's side in radii of the core ring: the face, with room to tilt, hop and grow. */
export const FACE_SIDE_IN_RINGS = 2.7;

/** The eyes' light: near white in the middle, warm at the edge. */
const HOT = [1, 0.985, 0.93] as const;
const WARM = [1, 0.72, 0.36] as const;
const SPIRAL_PERIOD = (Math.PI * 2 * 64) / 9;

const VERTEX = `#version 300 es
precision highp float;
uniform vec2 u_at;     // the head's place, in radii of the ring
uniform vec3 u_shape;  // roll, scale x, scale y
in vec2 a_corner;
out vec2 v_p;
void main() {
  vec2 q = a_corner * 1.02;
  v_p = q;
  float c = cos(u_shape.x), s = sin(u_shape.x);
  vec2 p = mat2(c, s, -s, c) * q * u_shape.yz + u_at;
  vec2 clip = p / ${(FACE_SIDE_IN_RINGS / 2).toFixed(4)};
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
out vec4 o;
uniform float u_ring;    // the ring's radius in device pixels
uniform float u_time;
uniform vec4 u_eye[2];   // x, y, half width, half height
uniform vec4 u_lid[2];   // top lid 0..1, its slant, cheek 0..1, bend
uniform vec4 u_mouth;    // x, y, half width, curve
uniform vec2 u_mouth2;   // open, alpha
uniform vec3 u_hot; uniform vec3 u_warm; uniform float u_light; uniform float u_dizzy; uniform float u_presence;
in vec2 v_p;
float box(vec2 p, vec2 b, float r) { vec2 d = abs(p) - b + r; return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r; }
float smax(float a, float b, float k) { float h = max(k - abs(a - b), 0.0) / k; return max(a, b) + h * h * k * 0.25; }
float eye(vec4 e, vec4 l) {
  vec2 p = v_p - e.xy;
  float k = p.x / max(e.z, 0.01);
  p.y -= l.w * (1.0 - k * k) * e.z;
  float r = min(e.z, e.w) * 0.98;
  float d = box(p, e.zw, r);
  // The top lid is a straight edge that comes down and can slant; the cheek is a round one that comes up.
  float lid = -e.w + l.x * 2.0 * e.w;
  float cs = cos(l.y), sn = sin(l.y);
  d = smax(d, l.x > 0.001 ? (lid - p.y) * cs + p.x * sn : -1.0, min(0.07, e.w * 0.5));
  float R = e.z * 1.35;
  float cy = e.w + R - l.z * 2.0 * e.w;
  if (l.z > 0.001) { d = smax(d, R - length(p - vec2(0.0, cy)), min(0.05, e.w * 0.4)); d = max(d, p.y - (cy - 0.67 * R) - 0.02 - (1.0 - smoothstep(0.0, 0.2, l.z)) * 2.0 * e.w); }
  return d;
}
void main() {
  float aa = 0.75 / u_ring;
  float a = 0.0, glow = 0.0, shade = 0.0, core = 0.0;
  for (int i = 0; i < 2; i++) {
    float d = eye(u_eye[i], u_lid[i]);
    float m = 1.0 - smoothstep(-aa, aa, d);
    if (u_dizzy > 0.01) {
      vec2 p = v_p - u_eye[i].xy; float s = i == 0 ? 1.0 : -1.0;
      float sp = sin(atan(p.y, p.x) * s + length(p) * 46.0 - u_time * 9.0);
      m *= mix(1.0, smoothstep(-0.25, 0.25, sp), u_dizzy);
    }
    a = max(a, m);
    core = max(core, m * (1.0 - smoothstep(-0.16, 0.0, d)));
    glow = max(glow, exp(-max(d, 0.0) * 9.0));
    shade = max(shade, 1.0 - smoothstep(0.0, 0.34, d));
  }
  if (u_mouth2.y > 0.01) {
    vec2 p = v_p - u_mouth.xy; float k = p.x / u_mouth.z;
    p.y -= u_mouth.w * (1.0 - k * k) * u_mouth.z;
    float th = 0.034;
    float h = max(u_mouth2.x, th);
    float d = box(p, vec2(u_mouth.z, h), min(h, u_mouth.z) * 0.98);
    float open = smoothstep(th * 1.2, th * 2.6, h);
    float line = 1.0 - smoothstep(-aa, aa, d);
    float rim = 1.0 - smoothstep(-aa, aa, abs(d + th * 0.7) - th * 0.7);
    a = max(a, mix(line, rim, open) * u_mouth2.y);
    shade = max(shade, max(line * open * 1.6, 0.8 * (1.0 - smoothstep(0.0, 0.2, d))) * u_mouth2.y);
    glow = max(glow, exp(-abs(d) * 14.0) * 0.6 * u_mouth2.y);
  }
  // A little shade under the light, or a bright core would wash the face out.
  float dark = clamp(shade, 0.0, 1.45) * 0.62 * min(1.0, u_light * 1.4);
  vec4 acc = vec4(vec3(0.05, 0.02, 0.0) * dark, dark);
  float g = glow * 0.5 * u_light;
  acc = vec4(u_warm * g, g) + acc * (1.0 - g);
  float m = a * min(1.0, 0.25 + u_light);
  vec3 col = mix(u_warm, u_hot, 0.55 + 0.45 * (1.0 - core)) ;
  acc = vec4(mix(u_hot, col, 0.35) * m, m) + acc * (1.0 - m);
  o = acc * (1.0 - smoothstep(0.93, 1.0, length(v_p))) * u_presence;
}`;

export class FaceLayer {
  readonly canvas: HTMLCanvasElement;
  readonly #gl: WebGL2RenderingContext;
  readonly #program: WebGLProgram;
  readonly #vao: WebGLVertexArrayObject;
  readonly #buffers: readonly WebGLBuffer[];
  readonly #uniforms: Map<string, WebGLUniformLocation>;

  private constructor(
    canvas: HTMLCanvasElement,
    gl: WebGL2RenderingContext,
    program: WebGLProgram,
    vao: WebGLVertexArrayObject,
    buffers: readonly WebGLBuffer[],
  ) {
    this.canvas = canvas;
    this.#gl = gl;
    this.#program = program;
    this.#vao = vao;
    this.#buffers = buffers;
    this.#uniforms = uniformLocations(gl, program);
  }

  /** Null when WebGL2 or the shader is missing: the Orb then has no face, as before. */
  static create(canvas: HTMLCanvasElement): FaceLayer | null {
    const gl = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false });
    if (gl === null) {
      return null;
    }
    const program = createProgram(gl, VERTEX, FRAGMENT);
    if (program === null) {
      return null;
    }
    const corners = new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]);
    const { vao, buffers } = createVertexArray(gl, program, [
      { data: corners, attributes: [{ name: 'a_corner', size: 2 }], perInstance: false },
    ]);
    return new FaceLayer(canvas, gl, program, vao, buffers);
  }

  /** Draws `face` on a canvas of `side` device pixels. */
  draw(face: Readonly<FaceFrame>, side: number, clock: number): void {
    const gl = this.#gl;
    if (gl.isContextLost()) {
      return;
    }
    if (this.canvas.width !== side) {
      this.canvas.width = side;
      this.canvas.height = side;
    }
    const u = this.#uniforms;
    gl.viewport(0, 0, side, side);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(this.#program);
    gl.bindVertexArray(this.#vao);
    gl.uniform2f(u.get('u_at') ?? null, face.x, face.y);
    gl.uniform3f(u.get('u_shape') ?? null, face.roll, face.scaleX, face.scaleY);
    gl.uniform1f(u.get('u_ring') ?? null, side / FACE_SIDE_IN_RINGS);
    gl.uniform1f(u.get('u_time') ?? null, clock % SPIRAL_PERIOD);
    gl.uniform4fv(u.get('u_eye') ?? null, face.eyes);
    gl.uniform4fv(u.get('u_lid') ?? null, face.lids);
    gl.uniform4fv(u.get('u_mouth') ?? null, face.mouth);
    gl.uniform2f(u.get('u_mouth2') ?? null, face.mouthOpen, 1);
    gl.uniform3f(u.get('u_hot') ?? null, HOT[0], HOT[1], HOT[2]);
    gl.uniform3f(u.get('u_warm') ?? null, WARM[0], WARM[1], WARM[2]);
    gl.uniform1f(u.get('u_light') ?? null, face.light);
    gl.uniform1f(u.get('u_dizzy') ?? null, face.dizzy);
    gl.uniform1f(u.get('u_presence') ?? null, face.presence);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
  }

  dispose(): void {
    this.#gl.deleteVertexArray(this.#vao);
    for (const buffer of this.#buffers) {
      this.#gl.deleteBuffer(buffer);
    }
    this.#gl.deleteProgram(this.#program);
  }
}

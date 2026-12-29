/**
 * Draws the marks of `effects.ts` into the backdrop's canvas: lines and circles
 * of light, one instance each. With no marks it touches the GPU not at all.
 */

import { type EffectsFrame, MARK_STRIDE, MAX_MARKS } from '../effects';
import { createProgram, createVertexArray, uniformLocations } from './program';

/** The thinnest line, in device pixels: a thinner one would flicker. */
const MIN_WIDTH = '1.2';

const VERTEX = `#version 300 es
precision highp float;
uniform vec2 u_view;   // canvas size, device px
uniform float u_ring;  // radius of the core ring, device px
in vec2 a_corner;
in vec4 a_line;        // from x, y, to x, y, in ring radii
in vec4 a_shape;       // radius, width, glow, opacity
in vec3 a_color;
out vec2 v_pos;
flat out vec2 v_line;
flat out vec4 v_shape;
flat out vec3 v_color;
void main() {
  vec2 from = a_line.xy * u_ring, delta = a_line.zw * u_ring - from;
  float radius = a_shape.x * u_ring, half_width = max(a_shape.y * u_ring, ${MIN_WIDTH}) * 0.5, glow = a_shape.z * u_ring;
  float reach = radius + half_width + glow + 1.0, len = length(delta);
  vec2 dir = len > 0.001 ? delta / len : vec2(1.0, 0.0);
  v_pos = dir * (a_corner.x < 0.0 ? -reach : len + reach) + vec2(-dir.y, dir.x) * a_corner.y * reach;
  v_line = delta;
  v_shape = vec4(radius, half_width, glow, a_shape.w);
  v_color = a_color;
  vec2 clip = (u_view * 0.5 + from + v_pos) / u_view * 2.0 - 1.0;
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
out vec4 o;
in vec2 v_pos;
flat in vec2 v_line;
flat in vec4 v_shape;
flat in vec3 v_color;
void main() {
  float along = clamp(dot(v_pos, v_line) / max(dot(v_line, v_line), 0.0001), 0.0, 1.0);
  float d = length(v_pos - v_line * along);
  if (v_shape.x > 0.0) { d = abs(d - v_shape.x); }
  float line = 1.0 - smoothstep(v_shape.y - 0.5, v_shape.y + 0.5, d);
  float glow = 1.0 - clamp((d - v_shape.y) / max(v_shape.z, 0.001), 0.0, 1.0);
  float a = v_shape.w * max(line, glow * glow * 0.45);
  o = vec4(v_color * a, a);
}`;

const QUAD = new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]);

export class EffectsLayer {
  readonly #gl: WebGL2RenderingContext;
  readonly #program: WebGLProgram;
  readonly #vao: WebGLVertexArrayObject;
  readonly #buffers: readonly WebGLBuffer[];
  readonly #marks: WebGLBuffer;
  readonly #view: WebGLUniformLocation | null;
  readonly #ring: WebGLUniformLocation | null;

  private constructor(gl: WebGL2RenderingContext, program: WebGLProgram, vao: WebGLVertexArrayObject, buffers: readonly WebGLBuffer[], marks: WebGLBuffer) {
    this.#gl = gl;
    this.#program = program;
    this.#vao = vao;
    this.#buffers = buffers;
    this.#marks = marks;
    const uniforms = uniformLocations(gl, program);
    this.#view = uniforms.get('u_view') ?? null;
    this.#ring = uniforms.get('u_ring') ?? null;
  }

  /** Null if the shader fails (logged): the Orb then has no effects. */
  static create(gl: WebGL2RenderingContext): EffectsLayer | null {
    const program = createProgram(gl, VERTEX, FRAGMENT);
    if (program === null) {
      return null;
    }
    const attributes = [{ name: 'a_line', size: 4 }, { name: 'a_shape', size: 4 }, { name: 'a_color', size: 3 }];
    const { vao, buffers } = createVertexArray(gl, program, [
      { data: QUAD, attributes: [{ name: 'a_corner', size: 2 }], perInstance: false },
      { data: new Float32Array(MAX_MARKS * MARK_STRIDE), attributes, perInstance: true },
    ]);
    const marks = buffers[1];
    return marks === undefined ? null : new EffectsLayer(gl, program, vao, buffers, marks);
  }

  /** Over what is drawn already, on a canvas of `width` by `height` whose core ring has a radius of `ring`, in device pixels. */
  draw({ marks, markCount }: EffectsFrame, width: number, height: number, ring: number): void {
    if (markCount === 0) {
      return;
    }
    const gl = this.#gl;
    gl.useProgram(this.#program);
    gl.bindVertexArray(this.#vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#marks);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, marks, 0, markCount * MARK_STRIDE);
    gl.uniform2f(this.#view, width, height);
    gl.uniform1f(this.#ring, ring);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, markCount);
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

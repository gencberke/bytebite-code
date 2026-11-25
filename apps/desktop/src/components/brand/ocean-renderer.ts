// Design (prototype, GEN-271): draws the ocean scene in characters on a WebGL canvas.
//
// Two passes. The first paints the scene one pixel for each character cell, a picture a few
// hundred pixels wide: the water's light and every swimmer, shaded denser toward its middle. The
// second covers the canvas: each pixel finds its cell, reads that one value and picks the
// character from a sheet of the density ramp. So a frame costs a handful of numbers on the CPU
// and two small draws on the GPU, whatever the window's size.
import { oceanSprites } from './ocean-sprites'
import { SWIMMER_COUNT, type Swimmer } from './ocean-swimmers'

/** Ink from faint to dense: the ramp of the ASCII hammerhead. */
const RAMP = ' .,:-=+*#%@'
/** A character cell's height over its font size, as in the `ascii-art` rule. */
const LINE_HEIGHT = 1.22

const VERTEX = `#version 300 es
void main() {
  vec2 corner = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`

// One pixel is one character cell. Red is how dense the cell's character is; green is 1 where a
// swimmer is and 0 where there is only water.
const SCENE = `#version 300 es
precision highp float;
const int COUNT = ${SWIMMER_COUNT};
uniform vec2 uGrid;
uniform float uCellAspect;
uniform float uTime;
uniform sampler2D uSprites;
uniform vec4 uPlace[COUNT];
uniform vec4 uLook[COUNT];
out vec4 cell;

// Light on water seen from above: a slow net of bright lines, stronger toward the light.
float water(vec2 p, float aspect) {
  vec2 q = p * 8.0;
  float t = uTime * 0.1;
  q += 0.6 * vec2(sin(q.y * 0.9 + t), cos(q.x * 0.8 - t * 0.8));
  float wave = sin(q.x * 1.9 + t) + sin(q.y * 2.3 - t * 1.3) + sin((q.x + q.y) * 1.4 + t * 0.7);
  float net = pow(1.0 - abs(wave) / 3.0, 28.0);
  float light = 1.0 - smoothstep(0.0, 1.3, distance(p, vec2(0.76 * aspect, 0.05)));
  return 0.36 * net * (0.25 + 0.75 * light);
}

void main() {
  // The cell's middle, in scene heights, y downward.
  vec2 p = vec2(gl_FragCoord.x * uCellAspect, uGrid.y - gl_FragCoord.y) / uGrid.y;
  float density = water(p, uGrid.x * uCellAspect / uGrid.y);
  float swimmer = 0.0;
  for (int i = 0; i < COUNT; i++) {
    vec4 place = uPlace[i];
    vec4 look = uLook[i];
    vec2 d = p - place.xy;
    float c = cos(place.z);
    float s = sin(place.z);
    // Along the body from the tail (0) to the head (1), and across it.
    vec2 body = vec2(d.x * c + d.y * s, d.y * c - d.x * s) / place.w + vec2(0.5, 0.0);
    float tail = 1.0 - clamp(body.x, 0.0, 1.0);
    body.y += look.y * tail * tail * sin(body.x * 5.0 - look.z);
    // A body on a turn bows toward the turn's middle; the picture is of a straight body.
    body.y -= look.w * (body.x - 0.5) * (body.x - 0.5);
    vec2 uv = (body - vec2(${oceanSprites.originS.toFixed(3)}, ${oceanSprites.originN.toFixed(3)})) / ${oceanSprites.extent.toFixed(3)};
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) continue;
    float sprite = floor(look.x);
    float depth = texture(uSprites, vec2((sprite + uv.x) / ${oceanSprites.count.toFixed(1)}, uv.y)).r;
    if (depth > 0.03) {
      // The hammerhead's shading: faint at the edge, dense where the body is thick.
      density = (0.18 + 0.82 * pow(depth, 0.6)) * fract(look.x) * 2.0;
      swimmer = 1.0;
    }
  }
  cell = vec4(density, swimmer, 0.0, 1.0);
}`

const GLYPHS = `#version 300 es
precision highp float;
uniform sampler2D uScene;
uniform sampler2D uGlyphs;
uniform vec2 uCell;
uniform vec2 uGrid;
uniform vec2 uResolution;
uniform vec3 uInk;
uniform vec3 uWater;
uniform vec2 uStrength;
out vec4 color;

void main() {
  vec2 px = vec2(gl_FragCoord.x, uResolution.y - gl_FragCoord.y);
  vec2 at = px / uCell;
  ivec2 cell = ivec2(floor(at));
  vec4 scene = texelFetch(uScene, ivec2(cell.x, int(uGrid.y) - 1 - cell.y), 0);
  float step = floor(clamp(scene.r, 0.0, 1.0) * ${(RAMP.length - 1).toFixed(1)} + 0.5);
  float ink = texture(uGlyphs, vec2((step + fract(at.x)) / ${RAMP.length.toFixed(1)}, fract(at.y))).r;
  float alpha = ink * mix(uStrength.x, uStrength.y, scene.g);
  color = vec4(mix(uWater, uInk, scene.g) * alpha, alpha);
}`

function compile(gl: WebGL2RenderingContext, fragment: string): WebGLProgram {
  const program = gl.createProgram()
  for (const [type, source] of [
    [gl.VERTEX_SHADER, VERTEX],
    [gl.FRAGMENT_SHADER, fragment]
  ] as const) {
    const shader = gl.createShader(type)
    if (!shader) throw new Error('no shader')
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? 'shader')
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? 'program')
  return program
}

function texture(gl: WebGL2RenderingContext, filter: number): WebGLTexture {
  const made = gl.createTexture()
  gl.bindTexture(gl.TEXTURE_2D, made)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  return made
}

/** The ramp's characters side by side, white on black, each in a cell of whole device pixels. */
function glyphSheet(font: string, fontPixels: number): { sheet: HTMLCanvasElement; width: number; height: number } {
  const sheet = document.createElement('canvas')
  const context = sheet.getContext('2d')
  if (!context) throw new Error('no 2d context')
  const face = `500 ${fontPixels}px ${font}`
  context.font = face
  const width = Math.max(1, Math.round(context.measureText('M').width))
  const height = Math.max(1, Math.round(fontPixels * LINE_HEIGHT))
  sheet.width = width * RAMP.length
  sheet.height = height
  context.font = face
  context.fillStyle = 'black'
  context.fillRect(0, 0, sheet.width, sheet.height)
  context.fillStyle = 'white'
  context.textBaseline = 'middle'
  context.textAlign = 'center'
  for (let i = 0; i < RAMP.length; i++) context.fillText(RAMP.charAt(i), (i + 0.5) * width, height / 2)
  return { sheet, width, height }
}

export type OceanLook = {
  /** The color of the swimmers and of the water's light, as red, green and blue from 0 to 1. */
  ink: [number, number, number]
  water: [number, number, number]
  /** How opaque the water's characters and the swimmers' characters are. */
  waterStrength: number
  inkStrength: number
}

export type OceanRenderer = {
  /** Fits the scene to the canvas: its size in device pixels and the font's size in them. */
  resize(width: number, height: number, font: string, fontPixels: number): void
  setLook(look: OceanLook): void
  /** Draws the scene with its swimmers placed and its light `time` seconds along. */
  draw(time: number, swimmers: (aspect: number) => Swimmer[]): void
  /** Columns and rows of characters, for a readout. */
  grid(): { cols: number; rows: number }
  dispose(): void
}

/** Sets the scene up on the canvas, or returns nothing where WebGL 2 is unavailable. */
export function createOceanRenderer(canvas: HTMLCanvasElement, sprites: TexImageSource): OceanRenderer | undefined {
  const gl = canvas.getContext('webgl2', { alpha: true, antialias: false, depth: false, stencil: false, premultipliedAlpha: true })
  if (!gl) return undefined

  const scene = compile(gl, SCENE)
  const glyphs = compile(gl, GLYPHS)
  const vertices = gl.createVertexArray()
  const spriteTexture = texture(gl, gl.LINEAR)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sprites)
  const sceneTexture = texture(gl, gl.NEAREST)
  const glyphTexture = texture(gl, gl.NEAREST)
  const target = gl.createFramebuffer()

  let cols = 1
  let rows = 1
  let cell = { width: 1, height: 1 }
  let look: OceanLook = { ink: [1, 1, 1], water: [1, 1, 1], waterStrength: 0.3, inkStrength: 0.3 }
  const place = new Float32Array(SWIMMER_COUNT * 4)
  const lookOf = new Float32Array(SWIMMER_COUNT * 4)

  return {
    resize(width, height, font, fontPixels) {
      canvas.width = width
      canvas.height = height
      const made = glyphSheet(font, fontPixels)
      cell = { width: made.width, height: made.height }
      cols = Math.ceil(width / cell.width)
      rows = Math.ceil(height / cell.height)
      gl.bindTexture(gl.TEXTURE_2D, glyphTexture)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, made.sheet)
      gl.bindTexture(gl.TEXTURE_2D, sceneTexture)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, cols, rows, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
      gl.bindFramebuffer(gl.FRAMEBUFFER, target)
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, sceneTexture, 0)
    },
    setLook(next) {
      look = next
    },
    draw(time, swimmers) {
      const cellAspect = cell.width / cell.height
      const all = swimmers((cols * cellAspect) / rows)
      all.forEach((swimmer, i) => {
        place.set([swimmer.x, swimmer.y, swimmer.heading, swimmer.length], i * 4)
        // The sprite's place and the ink share one number: the place is whole, the ink a half share.
        lookOf.set([swimmer.sprite + swimmer.ink * 0.4999, swimmer.wiggle, swimmer.phase, swimmer.bend], i * 4)
      })
      gl.bindVertexArray(vertices)

      gl.bindFramebuffer(gl.FRAMEBUFFER, target)
      gl.viewport(0, 0, cols, rows)
      gl.disable(gl.BLEND)
      gl.useProgram(scene)
      gl.uniform2f(gl.getUniformLocation(scene, 'uGrid'), cols, rows)
      gl.uniform1f(gl.getUniformLocation(scene, 'uCellAspect'), cellAspect)
      gl.uniform1f(gl.getUniformLocation(scene, 'uTime'), time)
      gl.uniform4fv(gl.getUniformLocation(scene, 'uPlace'), place)
      gl.uniform4fv(gl.getUniformLocation(scene, 'uLook'), lookOf)
      gl.activeTexture(gl.TEXTURE0)
      gl.bindTexture(gl.TEXTURE_2D, spriteTexture)
      gl.uniform1i(gl.getUniformLocation(scene, 'uSprites'), 0)
      gl.drawArrays(gl.TRIANGLES, 0, 3)

      gl.bindFramebuffer(gl.FRAMEBUFFER, null)
      gl.viewport(0, 0, canvas.width, canvas.height)
      gl.clearColor(0, 0, 0, 0)
      gl.clear(gl.COLOR_BUFFER_BIT)
      gl.useProgram(glyphs)
      gl.uniform2f(gl.getUniformLocation(glyphs, 'uCell'), cell.width, cell.height)
      gl.uniform2f(gl.getUniformLocation(glyphs, 'uGrid'), cols, rows)
      gl.uniform2f(gl.getUniformLocation(glyphs, 'uResolution'), canvas.width, canvas.height)
      gl.uniform3fv(gl.getUniformLocation(glyphs, 'uInk'), look.ink)
      gl.uniform3fv(gl.getUniformLocation(glyphs, 'uWater'), look.water)
      gl.uniform2f(gl.getUniformLocation(glyphs, 'uStrength'), look.waterStrength, look.inkStrength)
      gl.activeTexture(gl.TEXTURE0)
      gl.bindTexture(gl.TEXTURE_2D, sceneTexture)
      gl.uniform1i(gl.getUniformLocation(glyphs, 'uScene'), 0)
      gl.activeTexture(gl.TEXTURE1)
      gl.bindTexture(gl.TEXTURE_2D, glyphTexture)
      gl.uniform1i(gl.getUniformLocation(glyphs, 'uGlyphs'), 1)
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    },
    grid: () => ({ cols, rows }),
    dispose() {
      gl.getExtension('WEBGL_lose_context')?.loseContext()
    }
  }
}

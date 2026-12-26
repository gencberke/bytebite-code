// Draws a New session scene in characters on a WebGL canvas (GEN-271, GEN-272).
//
// Two passes. The first paints the scene one pixel for each character cell, a picture a few
// hundred pixels wide: the scene's field and every figure. Inside a figure a cell is shaded
// denser toward the middle; on its outline it takes a stroke, `/ \ | _ -`, that follows the
// outline's direction, so a small or far figure still reads as a drawn shape. The second pass
// covers the visible strip of the grid. Each pixel finds its cell, reads that one value and copies
// its pixel of the character from a sheet. Only the time and figures change from frame to frame, and
// each strip takes its own horizontal offset into that grid. A painted scene (painted-scene.ts) brings
// its cells ready made, so for it the first pass only keeps the quiet zone clear.
import { CELL_CHARACTERS, CellCanvas } from './cell-canvas'
import type { Scene } from './scene-definition'
import { sceneFieldShaders } from './scene-fields'
import { isPainted, type AnyScene, type ScenePicture } from './scene-picture'
import { drawShapes, EXTENT, ORIGIN_N, ORIGIN_S, PLAIN_TONE, REACH, SIZE, type ShapeSheet } from './scene-shapes'

/** Ink from faint to dense: the ramp of the ASCII hammerhead. */
const RAMP = ' .,:-=+*#%@'
/** Strokes for a figure's outline, after the ramp on the glyph sheet; `-` is the ramp's own. */
const STROKES = '_|/\\'
const GLYPHS = RAMP + STROKES
const DASH = RAMP.indexOf('-')
const STROKE = RAMP.length
/** A character cell's height over its font size, as in the `ascii-art` rule. */
const LINE_HEIGHT = 1.22

/** Maximum spare space along either dimension, in device pixels. */
const BUFFER_MARGIN = 128

/** Start exact. Leave room on both sides of a resize threshold so a handle moving back and
 * forth by a pixel cannot keep replacing a full-resolution WebGL drawing buffer. */
function bufferSize(size: number, current: number, initial: boolean) {
  if (initial) return size
  if (size <= current && current - size <= BUFFER_MARGIN) return current
  return size + BUFFER_MARGIN / 2
}

const float = (value: number) => value.toFixed(4)

const VERTEX = `#version 300 es
void main() {
  vec2 corner = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`

// One pixel is one character cell: red is the cell's glyph on the sheet, green how strongly it is
// inked, blue 1 for a figure and 0 for the field.
const sceneShader = (scene: Scene, deepest: number[]) => `#version 300 es
precision highp float;
const int COUNT = ${scene.cast.length};
const float DEEPEST[${deepest.length}] = float[](${deepest.map((depth) => float(Math.max(depth, 0.001))).join(', ')});
const vec2 ORIGIN = vec2(${float(ORIGIN_S)}, ${float(ORIGIN_N)});
uniform vec2 uGrid;
uniform float uCellAspect;
uniform float uTime;
uniform vec4 uCalm;
uniform sampler2D uShapes;
// Three for each figure: x, y and its heading's cosine and sine; length, shape, ink and bend;
// the tail's swing, where in its beat it is and how wide its wings are open.
uniform vec4 uFigures[COUNT * 3];
out vec4 cell;

const float FLOWER = ${float(RAMP.indexOf('*'))};
const float DOT = ${float(RAMP.indexOf('.'))};
const float UPRIGHT = ${float(STROKE + 1)};
const float RISING = ${float(STROKE + 2)};
const float FALLING = ${float(STROKE + 3)};
${sceneFieldShaders[scene.field]}

// The stroke for an outline whose outward direction is 'outward', in scene units, y downward.
float stroke(vec2 outward) {
  // Along the outline, measured in cells: a cell is narrower than it is tall.
  vec2 along = vec2(-outward.y / uCellAspect, outward.x);
  float slope = atan(abs(along.y), abs(along.x));
  if (slope < 0.4) return outward.y > 0.0 ? ${float(STROKE)} : ${float(DASH)};
  if (slope > 1.17) return ${float(STROKE + 1)};
  return along.x * along.y < 0.0 ? ${float(STROKE + 2)} : ${float(STROKE + 3)};
}

void main() {
  // The cell's middle, in scene heights, y downward.
  vec2 p = vec2(gl_FragCoord.x * uCellAspect, uGrid.y - gl_FragCoord.y) / uGrid.y;
  vec2 cellSize = vec2(uCellAspect, 1.0) / uGrid.y;
  // 0 inside the quiet zone, 1 outside it. The zone is a superellipse, nearly a rounded
  // rectangle, the shape of the column in front, and gives way gradually. Nothing is drawn inside it.
  float quiet = 1.0;
  if (uCalm.z > 0.0) {
    vec2 q = (p - uCalm.xy) / uCalm.zw;
    q *= q;
    quiet = smoothstep(0.9, 1.35, sqrt(sqrt(dot(q, q))));
    if (quiet <= 0.0) {
      cell = vec4(0.0);
      return;
    }
  }

  float mark = -1.0;
  float ink = 1.0;
  vec2 at = floor(vec2(gl_FragCoord.x, uGrid.y - gl_FragCoord.y));
  float density = field(p, at, uGrid.x * uCellAspect / uGrid.y, mark, ink);
  ink *= quiet;
  float glyph = floor(clamp(density, 0.0, 1.0) * ${float(RAMP.length - 1)} + 0.5);
  if (mark >= 0.0) glyph = mark;
  float figure = 0.0;
  for (int i = 0; i < COUNT; i++) {
    vec4 place = uFigures[i * 3];
    vec4 shape = uFigures[i * 3 + 1];
    vec4 swim = uFigures[i * 3 + 2];
    vec2 d = p - place.xy;
    // Along the body from the tail (0) to the head (1), and across it, in body lengths.
    vec2 body = vec2(dot(d, place.zw), d.y * place.z - d.x * place.w) / shape.x + vec2(0.5, 0.0);
    if (abs(body.y) > 0.56 || body.x < -0.06 || body.x > 1.06) continue;
    float tail = 1.0 - clamp(body.x, 0.0, 1.0);
    body.y += swim.x * tail * tail * sin(body.x * 5.0 - swim.y);
    // A body on a turn bows toward the turn's middle; the picture is of a straight body.
    body.y -= shape.w * (body.x - 0.5) * (body.x - 0.5);
    // A wing beat narrows the body across.
    body.y /= swim.z;
    vec2 uv = (body - ORIGIN) / ${float(EXTENT)};
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) continue;
    int picture = int(shape.y);
    vec4 texel = texture(uShapes, vec2((float(picture) + uv.x) / ${float(deepest.length)}, uv.y));
    vec3 decoded = (texel.rgb * 255.0 - 127.5) / 127.5;
    // How far inside the outline the cell's middle lies, in scene heights; negative outside.
    float depth = decoded.x * ${float(REACH)} * shape.x;
    // Narrowed, the outline runs steeper along the body and every point lies nearer to it.
    vec2 outward = vec2(decoded.y, decoded.z / swim.z);
    depth *= length(decoded.yz + 1e-6) / length(outward + 1e-6);
    // Out of the body, turned from the picture's axes to the scene's.
    vec2 normal = normalize(outward.x * place.zw + outward.y * vec2(-place.w, place.z) + 1e-6);
    // The outline is the band of cells it passes through: within half a cell of it, measured
    // across it, on either side. So a body thinner than a cell is still one unbroken stroke.
    float band = 0.5 * dot(abs(normal), cellSize);
    // Past the sheet's reach the distance is only "far outside", which never marks a cell.
    if (depth <= -3.0 * band || decoded.x < -0.98) continue;
    bool soft = swim.w > 0.5;
    // A soft figure has no outline and melts into what is behind it.
    if (soft && depth <= 0.0) continue;
    if (depth <= -band) {
      // The next cell out stays clear, so the field and further figures never run into the
      // outline. Inside the quiet zone the figure is not drawn, so neither is its margin.
      if (quiet > 0.0) {
        glyph = 0.0;
        figure = 0.0;
      }
      continue;
    }
    figure = 1.0;
    if (depth < band && !soft) {
      glyph = stroke(normal);
      ink = mix(0.62, 1.0, shape.z) * quiet;
    } else {
      // The hammerhead's shading: light near the edge, dense where the body is thick. A far
      // figure is shaded lighter as well as inked fainter. The shape's own tone darkens or lightens it.
      float fill = ((soft ? 0.05 : 0.18) + 0.82 * pow(depth / (DEEPEST[picture] * shape.x), 0.6)) * mix(0.45, 1.0, shape.z);
      fill *= texel.a * ${float(255 / PLAIN_TONE)};
      glyph = floor(clamp(fill, 0.0, 1.0) * ${float(RAMP.length - 1)} + 0.5);
      ink = mix(0.5, 1.0, shape.z) * quiet;
    }
  }
  cell = vec4(glyph / 255.0, ink, figure, 1.0);
}`

const CHARACTERS = `#version 300 es
precision highp float;
uniform sampler2D uScene;
uniform sampler2D uGlyphs;
// A cell's width and height in device pixels, and their inverses.
uniform vec4 uCell;
// Buffer height, rows and horizontal offset in the full scene.
uniform vec3 uFlip;
uniform vec3 uInk;
uniform vec3 uField;
uniform vec2 uStrength;
out vec4 color;

void main() {
  vec2 pixel = vec2(gl_FragCoord.x + uFlip.z, uFlip.x - gl_FragCoord.y);
  vec2 at = floor(pixel * uCell.zw);
  vec4 scene = texelFetch(uScene, ivec2(at.x, uFlip.y - 1.0 - at.y), 0);
  float glyph = floor(scene.r * 255.0 + 0.5);
  float ink = texelFetch(uGlyphs, ivec2(pixel - at * uCell.xy + vec2(glyph * uCell.x, 0.0)), 0).r;
  float alpha = ink * scene.g * mix(uStrength.x, uStrength.y, scene.b);
  color = vec4(mix(uField, uInk, scene.b) * alpha, alpha);
}`

/** A linked program; its shaders are released once linked, and everything is released on failure. */
function compile(gl: WebGL2RenderingContext, fragment: string): WebGLProgram {
  const program = gl.createProgram()
  const shaders: WebGLShader[] = []
  try {
    for (const [type, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, fragment]
    ] as const) {
      const shader = gl.createShader(type)
      if (!shader) throw new Error('no shader')
      shaders.push(shader)
      gl.shaderSource(shader, source)
      gl.compileShader(shader)
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? 'shader')
      gl.attachShader(program, shader)
    }
    gl.linkProgram(program)
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? 'program')
    return program
  } catch (error) {
    gl.deleteProgram(program)
    throw error
  } finally {
    const attached = gl.getAttachedShaders(program) ?? []
    for (const shader of shaders) {
      if (attached.includes(shader)) gl.detachShader(program, shader)
      gl.deleteShader(shader)
    }
  }
}

/** The program's uniform locations by name, looked up once. */
function uniforms<Name extends string>(gl: WebGL2RenderingContext, program: WebGLProgram, names: readonly Name[]) {
  return Object.fromEntries(names.map((name) => [name, gl.getUniformLocation(program, name)])) as Record<
    Name,
    WebGLUniformLocation | null
  >
}

/** A texture on `unit`, left bound there for the renderer's life. */
function texture(gl: WebGL2RenderingContext, unit: number, filter: number): WebGLTexture {
  const made = gl.createTexture()
  gl.activeTexture(gl.TEXTURE0 + unit)
  gl.bindTexture(gl.TEXTURE_2D, made)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  return made
}

/** The glyphs side by side, white on black, each in a cell of whole device pixels. */
function glyphSheet(
  glyphs: string,
  face: string,
  fontPixels: number
): { sheet: HTMLCanvasElement; width: number; height: number } {
  const sheet = document.createElement('canvas')
  const context = sheet.getContext('2d')
  if (!context) throw new Error('no 2d context')
  context.font = face
  const width = Math.max(1, Math.round(context.measureText('M').width))
  const height = Math.max(1, Math.round(fontPixels * LINE_HEIGHT))
  sheet.width = width * glyphs.length
  sheet.height = height
  context.font = face
  context.fillStyle = 'black'
  context.fillRect(0, 0, sheet.width, sheet.height)
  context.fillStyle = 'white'
  context.textBaseline = 'middle'
  context.textAlign = 'center'
  for (let i = 0; i < glyphs.length; i++) context.fillText(glyphs.charAt(i), (i + 0.5) * width, height / 2)
  return { sheet, width, height }
}

export type SceneLook = {
  /** The color of the figures and of the field, as red, green and blue from 0 to 1. */
  ink: [number, number, number]
  field: [number, number, number]
  /** How opaque the field's characters and the figures' characters are. */
  fieldStrength: number
  inkStrength: number
}

/**
 * Where the scene keeps quiet, under the text and controls in front of it: a superellipse, nearly a
 * rounded rectangle, whose middle is in shares of the canvas and whose half-width and half-height
 * are in device pixels.
 */
export type SceneCalm = { x: number; y: number; width: number; height: number }

export type SceneRenderer = {
  /**
   * Fit the full grid in device pixels and draw just `strip` when given. The buffer can have up
   * to `BUFFER_MARGIN` spare pixels beyond the drawn area at its right and bottom.
   */
  resize(width: number, height: number, font: string, fontPixels: number, strip?: { x: number; width: number }): void
  setLook(look: SceneLook): void
  setCalm(calm: SceneCalm | undefined): void
  /** Draws the scene `time` seconds along, as `picture` has it. */
  draw(time: number, picture: ScenePicture): void
  /** Columns and rows of characters, and how wide the scene is for its height. */
  grid(): { cols: number; rows: number; aspect: number }
  dispose(): void
}

/** Each scene's shapes, drawn once for the app's life. */
const sheets = new WeakMap<Scene, ShapeSheet>()

function sheetOf(scene: Scene) {
  const sheet = sheets.get(scene) ?? drawShapes(scene.shapes)
  sheets.set(scene, sheet)
  return sheet
}

const contextOptions: WebGLContextAttributes = {
  alpha: true,
  antialias: false,
  depth: false,
  stencil: false,
  premultipliedAlpha: true
}

type SceneEdges = {
  buffer: OffscreenCanvas
  gl: WebGL2RenderingContext
  left: ImageBitmapRenderingContext
  right: ImageBitmapRenderingContext
}

/** In WKWebView, presenting bitmaps avoids keeping two WebGL layers under the scrolling text.
 * Check offscreen WebGL before committing either visible canvas to a context type. */
export function sceneEdges(left: HTMLCanvasElement, right: HTMLCanvasElement): SceneEdges | undefined {
  if (typeof OffscreenCanvas === 'undefined' || typeof ImageBitmapRenderingContext === 'undefined') return
  let gl: WebGL2RenderingContext | null = null
  try {
    const buffer = new OffscreenCanvas(1, 1)
    if (typeof buffer.transferToImageBitmap !== 'function') return
    gl = buffer.getContext('webgl2', contextOptions)
    if (!gl) return
    const leftView = left.getContext('bitmaprenderer')
    const rightView = right.getContext('bitmaprenderer')
    if (leftView && rightView) return { buffer, gl, left: leftView, right: rightView }
  } catch {
    // Older WebKit versions can expose OffscreenCanvas without offscreen WebGL.
  }
  gl?.getExtension('WEBGL_lose_context')?.loseContext()
}

/** Sets the scene up on the canvas, or returns nothing where WebGL 2 is unavailable. */
export function createSceneRenderer(
  canvas: HTMLCanvasElement,
  scene: AnyScene,
  edges?: SceneEdges
): SceneRenderer | undefined {
  const gl: WebGL2RenderingContext | null = edges?.gl ?? canvas.getContext('webgl2', contextOptions)
  if (!gl) return undefined
  try {
    const pass = isPainted(scene) ? paintedCells(gl) : computedCells(gl, scene, sheetOf(scene))
    return setUpScene(edges?.buffer ?? canvas, gl, pass, edges)
  } catch (error) {
    // Whatever was made before the failure goes with the context, which the scene gives up.
    gl.getExtension('WEBGL_lose_context')?.loseContext()
    throw error
  }
}

/** The grid of character cells, and the quiet zone in the scene's own unit, its height. */
type CellGrid = { cols: number; rows: number; cellAspect: number }

/** The first pass: fills the texture on unit 1 with one pixel for each character cell. */
type CellPass = {
  /** The characters the cells count from. */
  glyphs: string
  /** Fits the grid, whose texture has just been given its size. */
  resize(grid: CellGrid, texture: WebGLTexture): void
  setCalm(calm: SceneCalm | undefined): void
  /** Fills at least the columns from `first` to `end`. */
  draw(time: number, picture: ScenePicture, first: number, end: number): void
}

/** A scene file's cells, worked out on the GPU from its field and figures. */
function computedCells(gl: WebGL2RenderingContext, definition: Scene, sheet: ShapeSheet): CellPass {
  const scene = compile(gl, sceneShader(definition, sheet.deepest))
  const at = uniforms(gl, scene, ['uGrid', 'uCellAspect', 'uTime', 'uCalm', 'uShapes', 'uFigures'])
  texture(gl, 0, gl.LINEAR)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, sheet.width, SIZE, 0, gl.RGBA, gl.UNSIGNED_BYTE, sheet.pixels)
  const target = gl.createFramebuffer()
  gl.useProgram(scene)
  gl.uniform1i(at.uShapes, 0)
  let rows = 0
  return {
    glyphs: GLYPHS,
    resize(grid, cells) {
      rows = grid.rows
      gl.bindFramebuffer(gl.FRAMEBUFFER, target)
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, cells, 0)
      gl.useProgram(scene)
      gl.uniform2f(at.uGrid, grid.cols, rows)
      gl.uniform1f(at.uCellAspect, grid.cellAspect)
    },
    setCalm(calm) {
      gl.useProgram(scene)
      gl.uniform4f(at.uCalm, calm?.x ?? 0, calm?.y ?? 0, calm?.width ?? 0, calm?.height ?? 0)
    },
    draw(time, picture, first, end) {
      if (picture instanceof CellCanvas) return
      gl.bindFramebuffer(gl.FRAMEBUFFER, target)
      gl.viewport(first, 0, end - first, rows)
      gl.useProgram(scene)
      gl.uniform1f(at.uTime, time)
      gl.uniform4fv(at.uFigures, picture)
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    }
  }
}

/** A painted scene's cells, uploaded as they are but for the quiet zone. */
function paintedCells(gl: WebGL2RenderingContext): CellPass {
  let grid: CellGrid = { cols: 0, rows: 0, cellAspect: 1 }
  let calm: SceneCalm | undefined
  // The cells the quiet zone reaches, and the share of its ink each of them keeps.
  let faded = new Uint32Array(0)
  let shares = new Float32Array(0)
  let shown = new Uint8Array(0)
  const keepQuiet = () => {
    const { cols, rows, cellAspect } = grid
    const reached: number[] = []
    const kept: number[] = []
    for (let y = 0; calm && y < rows; y++)
      for (let x = 0; x < cols; x++) {
        // The same superellipse as in `sceneShader`.
        const across = (((x + 0.5) * cellAspect) / rows - calm.x) / calm.width
        const down = ((rows - y - 0.5) / rows - calm.y) / calm.height
        const edge = Math.max(0, (Math.sqrt(Math.hypot(across ** 2, down ** 2)) - 0.9) / 0.45)
        if (edge >= 1) continue
        reached.push(y * cols + x)
        kept.push(edge * edge * (3 - 2 * edge))
      }
    faded = Uint32Array.from(reached)
    shares = Float32Array.from(kept)
  }
  return {
    glyphs: CELL_CHARACTERS,
    resize(next) {
      grid = next
      shown = new Uint8Array(grid.cols * grid.rows * 4)
    },
    setCalm(next) {
      calm = next
      keepQuiet()
    },
    draw(_time, picture) {
      if (!(picture instanceof CellCanvas) || picture.pixels.length !== shown.length) return
      shown.set(picture.pixels)
      for (let i = 0; i < faded.length; i++) shown[faded[i]! * 4 + 1]! *= shares[i]!
      gl.activeTexture(gl.TEXTURE1)
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, grid.cols, grid.rows, gl.RGBA, gl.UNSIGNED_BYTE, shown)
    }
  }
}

function setUpScene(
  canvas: HTMLCanvasElement | OffscreenCanvas,
  gl: WebGL2RenderingContext,
  pass: CellPass,
  edges?: SceneEdges
): SceneRenderer {
  const characters = compile(gl, CHARACTERS)
  const charactersAt = uniforms(gl, characters, ['uScene', 'uGlyphs', 'uCell', 'uFlip', 'uInk', 'uField', 'uStrength'])

  // Unit 0 holds a scene file's shapes, unit 1 the scene, unit 2 the glyphs; nothing rebinds them.
  const sceneTexture = texture(gl, 1, gl.NEAREST)
  texture(gl, 2, gl.NEAREST)
  gl.bindVertexArray(gl.createVertexArray())
  gl.disable(gl.BLEND)

  gl.useProgram(characters)
  gl.uniform1i(charactersAt.uScene, 1)
  gl.uniform1i(charactersAt.uGlyphs, 2)

  // No grid until the first resize, which allocates the scene's texture.
  let cols = 0
  let rows = 0
  let cell = { width: 1, height: 1 }
  let view = { x: 0, width: 1, height: 1, right: 0 }
  // The font used for the current glyph texture and whether it had loaded.
  let drawnFace = ''
  let calm: SceneCalm | undefined
  /** The scene's width for its height; the grid may reach a little past the canvas. */
  const aspect = () => (cols * cell.width) / (rows * cell.height)

  const placeCalm = () => {
    if (!calm || !rows) return pass.setCalm(undefined)
    // The ellipse in scene heights, the scene's own unit.
    const height = rows * cell.height
    pass.setCalm({ x: calm.x * aspect(), y: calm.y, width: calm.width / height, height: calm.height / height })
  }

  return {
    resize(width, height, font, fontPixels, strip) {
      const face = `500 ${fontPixels}px ${font}`
      // A font that loads after the sheet was drawn with its stand-in needs a new sheet.
      let gridChanged = false
      const wanted = `${face} ${document.fonts.check(face, pass.glyphs)}`
      if (wanted !== drawnFace) {
        // The sheet first: if it cannot be drawn, the canvas keeps its size and nothing has changed.
        const made = glyphSheet(pass.glyphs, face, fontPixels)
        gl.activeTexture(gl.TEXTURE2)
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, made.sheet)
        cell = { width: made.width, height: made.height }
        gridChanged = true
        drawnFace = wanted
      }
      // Assigning either side makes the browser replace the drawing buffer, even with the same number.
      const bufferWidth = bufferSize(strip?.width ?? width, canvas.width, !cols)
      const bufferHeight = bufferSize(height, canvas.height, !rows)
      if (canvas.width !== bufferWidth) canvas.width = bufferWidth
      if (canvas.height !== bufferHeight) canvas.height = bufferHeight
      const span = strip?.width ?? width
      view = { x: strip?.x ?? 0, width: span, height, right: width - span }
      if (edges) {
        for (const { canvas: output } of [edges.left, edges.right]) {
          if (output.width !== bufferWidth) output.width = bufferWidth
          if (output.height !== bufferHeight) output.height = bufferHeight
        }
      }
      const nextCols = Math.ceil(width / cell.width)
      const nextRows = Math.ceil(height / cell.height)
      if (nextCols !== cols || nextRows !== rows) {
        cols = nextCols
        rows = nextRows
        gl.activeTexture(gl.TEXTURE1)
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, cols, rows, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
        gridChanged = true
      }
      if (gridChanged) pass.resize({ cols, rows, cellAspect: cell.width / cell.height }, sceneTexture)
      placeCalm()
      gl.useProgram(characters)
      gl.uniform4f(charactersAt.uCell, cell.width, cell.height, 1 / cell.width, 1 / cell.height)
    },
    setLook(look) {
      gl.useProgram(characters)
      gl.uniform3fv(charactersAt.uInk, look.ink)
      gl.uniform3fv(charactersAt.uField, look.field)
      gl.uniform2f(charactersAt.uStrength, look.fieldStrength, look.inkStrength)
    },
    setCalm(next) {
      calm = next
      placeCalm()
    },
    draw(time, picture) {
      // Keep the original cell coordinates even when the strip starts partway through a glyph.
      const first = Math.floor(view.x / cell.width)
      const end = edges ? cols : Math.ceil((view.x + view.width) / cell.width)
      pass.draw(time, picture, first, end)

      gl.bindFramebuffer(gl.FRAMEBUFFER, null)
      // The view is the buffer's top left corner; WebGL counts rows from the bottom.
      gl.viewport(0, canvas.height - view.height, view.width, view.height)
      gl.useProgram(characters)
      gl.uniform3f(charactersAt.uFlip, canvas.height, rows, view.x)
      gl.drawArrays(gl.TRIANGLES, 0, 3)
      if (edges && !gl.isContextLost()) {
        // A transfer replaces only the drawing buffer. The cell texture serves both strips.
        edges.left.transferFromImageBitmap(edges.buffer.transferToImageBitmap())
        gl.uniform3f(charactersAt.uFlip, canvas.height, rows, view.right)
        gl.drawArrays(gl.TRIANGLES, 0, 3)
        edges.right.transferFromImageBitmap(edges.buffer.transferToImageBitmap())
      }
    },
    grid: () => ({ cols, rows, aspect: aspect() }),
    dispose() {
      gl.getExtension('WEBGL_lose_context')?.loseContext()
    }
  }
}

// Preview only: textured glass over a soft light, as another kind of still background for New session.
// The app does not use it. The light takes the scenes' own color, so it follows the theme (D-102).
import { useEffect, useRef, type RefObject } from 'react'
import { lookOf } from './scene-backdrop'

export type GlassKind = 'wave' | 'reeded' | 'frosted'

const KINDS: Record<GlassKind, number> = { wave: 0, reeded: 1, frosted: 2 }

/** How far past the quiet element the quiet reaches on every side, in CSS pixels, as for the scenes. */
const QUIET_MARGIN = 52

const VERTEX = `#version 300 es
void main() {
  vec2 corner = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`

// Lengths are in CSS pixels, y downward, so a rib keeps its width in every window.
const FRAGMENT = `#version 300 es
precision highp float;
uniform vec2 uSize;
uniform float uScale;
uniform int uKind;
uniform vec3 uColor;
uniform float uStrength;
// 1 where the light is brighter than the panel, -1 where it is darker, so a groove always recedes.
uniform float uLit;
// The quiet zone's middle and half sizes, and the share of the light it keeps.
uniform vec4 uCalm;
uniform float uKept;
out vec4 color;

float hash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * 0.1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + 1.0), f.x), f.y);
}

// The light behind the glass, from 0 to 1: a low horizon that rises toward one side.
float light(vec2 at) {
  vec2 p = at / uSize;
  float horizon = p.y + 0.16 * sin(p.x * 3.4 + 0.6) + 0.22 * (noise(p * vec2(2.6, 1.8) + 4.0) - 0.5);
  float low = smoothstep(0.42, 1.12, horizon);
  float high = 0.3 * smoothstep(0.5, 0.0, distance(p, vec2(0.86, 0.02)));
  return low + high;
}

void main() {
  vec2 at = vec2(gl_FragCoord.x, uSize.y * uScale - gl_FragCoord.y) / uScale;
  vec2 seen = at;
  float shade = 1.0;
  if (uKind < 2) {
    float rib = uKind == 0 ? 20.0 : 26.0;
    float x = at.x;
    if (uKind == 0) x += 20.0 * sin(at.y / 76.0) + 7.0 * sin(at.y / 33.0 + 1.0);
    // Each rib is a lens: it shows the light squeezed from side to side, and bent up at its edges.
    float across = fract(x / rib) - 0.5;
    seen.x += across * (uKind == 0 ? 190.0 : 260.0);
    seen.y += (across * across - 0.08) * (uKind == 0 ? 240.0 : 420.0);
    float groove = pow(abs(across) * 2.0, 5.0);
    float ridge = smoothstep(0.2, 0.0, abs(across + 0.2));
    shade = 1.0 + uLit * (0.16 * ridge - 0.5 * groove);
  }
  float amount = light(seen) * shade;
  // Frosted glass is mostly grain; elsewhere a little of it keeps the gradient from banding.
  amount *= 1.0 + (hash(floor(at * 1.5)) - 0.5) * (uKind == 2 ? 0.34 : 0.1);
  float quiet = 1.0;
  if (uCalm.z > 0.0) {
    vec2 q = (at - uCalm.xy) / uCalm.zw;
    q *= q;
    quiet = mix(uKept, 1.0, smoothstep(0.9, 1.6, sqrt(sqrt(dot(q, q)))));
  }
  float alpha = clamp(amount * quiet * uStrength, 0.0, 1.0);
  color = vec4(uColor * alpha, alpha);
}`

type Pane = {
  kind: GlassKind
  width: number
  height: number
  scale: number
  color: [number, number, number]
  strength: number
  lit: 1 | -1
  calm?: { x: number; y: number; width: number; height: number }
  kept: number
}

type Painter = { canvas: HTMLCanvasElement; paint(pane: Pane): void }

function createPainter(): Painter | undefined {
  const canvas = document.createElement('canvas')
  const gl = canvas.getContext('webgl2', { antialias: false, depth: false })
  if (!gl) return undefined
  const program = gl.createProgram()
  for (const [type, source] of [
    [gl.VERTEX_SHADER, VERTEX],
    [gl.FRAGMENT_SHADER, FRAGMENT]
  ] as const) {
    const shader = gl.createShader(type)
    if (!shader) return undefined
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return undefined
  gl.useProgram(program)
  const at = (name: string) => gl.getUniformLocation(program, name)
  const places = {
    size: at('uSize'),
    scale: at('uScale'),
    kind: at('uKind'),
    color: at('uColor'),
    strength: at('uStrength'),
    lit: at('uLit'),
    calm: at('uCalm'),
    kept: at('uKept')
  }
  return {
    canvas,
    paint({ kind, width, height, scale, color, strength, lit, calm, kept }) {
      canvas.width = Math.round(width * scale)
      canvas.height = Math.round(height * scale)
      gl.viewport(0, 0, canvas.width, canvas.height)
      gl.uniform2f(places.size, width, height)
      gl.uniform1f(places.scale, scale)
      gl.uniform1i(places.kind, KINDS[kind])
      gl.uniform3f(places.color, ...color)
      gl.uniform1f(places.strength, strength)
      gl.uniform1f(places.lit, lit)
      gl.uniform4f(places.calm, calm?.x ?? 0, calm?.y ?? 0, calm?.width ?? 0, calm?.height ?? 0)
      gl.uniform1f(places.kept, kept)
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    }
  }
}

/** One painter draws every pane; a pane keeps only its finished picture, not a GPU context. */
let shared: Painter | undefined
const painter = () => (shared ??= createPainter())

type GlassBackdropProps = {
  glass: GlassKind
  /** What the light stays quiet behind, such as the greeting and its composer. */
  quiet?: RefObject<HTMLElement | null>
  /** The share of the light that stays behind `quiet`. */
  kept?: number
}

/** Still glass that fills its box, painted again only when its size, quiet zone or theme changes. */
export function GlassBackdrop({ glass, quiet, kept = 0.3 }: GlassBackdropProps) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const canvas = ref.current
    const context = canvas?.getContext('2d')
    if (!canvas || !context) return
    const paint = () => {
      const box = canvas.getBoundingClientRect()
      const source = painter()
      if (!source || box.width < 1 || box.height < 1) return
      const around = quiet?.current?.getBoundingClientRect()
      const scale = window.devicePixelRatio || 1
      const { ink, field } = lookOf(canvas)
      const dark = 0.2126 * ink[0] + 0.7152 * ink[1] + 0.0722 * ink[2] > 0.5
      source.paint({
        kind: glass,
        width: box.width,
        height: box.height,
        scale,
        color: field,
        strength: dark ? 0.46 : 0.3,
        lit: dark ? 1 : -1,
        calm: around && {
          x: around.left + around.width / 2 - box.left,
          y: around.top + around.height / 2 - box.top,
          width: around.width / 2 + QUIET_MARGIN,
          height: around.height / 2 + QUIET_MARGIN
        },
        kept
      })
      canvas.width = source.canvas.width
      canvas.height = source.canvas.height
      context.drawImage(source.canvas, 0, 0)
    }
    const resized = new ResizeObserver(paint)
    resized.observe(canvas)
    if (quiet?.current) resized.observe(quiet.current)
    const themed = new MutationObserver(paint)
    themed.observe(document.documentElement, { attributes: true, attributeFilter: ['class', 'data-theme', 'style'] })
    return () => {
      resized.disconnect()
      themed.disconnect()
    }
  }, [glass, quiet, kept])
  return <canvas ref={ref} aria-hidden="true" className="block size-full text-chat-foreground-strong" />
}

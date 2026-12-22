import DOMPurify from 'dompurify'
import { renderAsync } from 'pele/lazy'
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from '@/components/ui/dialog'

let serial = 0

/** Produce one inert, detached drawing. Layout is shared by the thumbnail and the full-size dialog. */
export async function renderDiagram(code: string, signal: AbortSignal) {
  const { svg } = await renderAsync(code, {
    idPrefix: `chat-diagram-${++serial}-`,
    links: false,
    images: false,
    autoDirection: false,
    maxEdges: 160,
    outputLimit: 512000
  })
  if (signal.aborted) return
  const fragment = DOMPurify.sanitize(svg, {
    USE_PROFILES: { svg: true },
    FORBID_TAGS: ['a', 'image', 'style', 'foreignObject', 'use', 'animate', 'animateColor', 'animateMotion', 'mpath', 'animateTransform', 'set'],
    FORBID_ATTR: ['href', 'xlink:href', 'src', 'srcset'],
    RETURN_DOM_FRAGMENT: true
  })
  const drawing = fragment.querySelector('svg')
  if (!drawing) return
  // Pele uses inline CSS variables for its palette. Only local marker references may use url().
  for (const element of fragment.querySelectorAll('*')) {
    for (const { name, value } of Array.from(element.attributes)) {
      if (/url\s*\(|image-set\s*\(|@import|\\|\/\*/i.test(value) && !/^url\(#[\w.-]+\)$/.test(value))
        element.removeAttribute(name)
    }
  }
  const palette = {
    bg: 'chat-code-surface',
    fg: 'chat-foreground-strong',
    muted: 'chat-foreground-faint',
    line: 'chat-foreground',
    surface: 'background',
    'surface-alt': 'accent',
    border: 'chat-foreground-faint',
    accent: 'syntax-function',
    critical: 'destructive',
    font: 'font-sans',
    'font-mono': 'font-mono'
  }
  for (const [key, token] of Object.entries(palette)) drawing.style.setProperty(`--pele-${key}`, `var(--${token})`)
  const series = ['function', 'string', 'keyword', 'number', 'constant', 'type']
  for (let i = 0; i < 8; i++)
    drawing.style.setProperty(`--pele-series-${i + 1}`, `var(--syntax-${series[i % series.length]})`)
  return <ChatDiagram drawing={drawing} />
}

function ChatDiagram({ drawing }: { drawing: SVGSVGElement }) {
  return (
    <Dialog>
      <DialogTrigger asChild>
        {/* ui-check-ignore raw-button: the drawing itself is the control */}
        <button
          type="button"
          aria-label="Expand diagram"
          className="flex w-full cursor-zoom-in justify-center overflow-hidden px-3 py-2 focus-ring [&_svg]:h-auto [&_svg]:max-h-96 [&_svg]:max-w-full"
          ref={(host) => {
            if (host) host.replaceChildren(drawing)
          }}
        />
      </DialogTrigger>
      <DialogContent
        className="max-h-[calc(100dvh-2rem)] overflow-auto sm:max-w-4xl"
        aria-describedby={undefined}
        onKeyDown={(event) => event.stopPropagation()}
      >
        <DialogTitle className="sr-only">Mermaid diagram</DialogTitle>
        <div
          className="min-w-0 overflow-auto"
          ref={(host) => {
            if (!host) return
            // Keep local SVG IDs, such as arrowheads, independent of the thumbnail.
            const expanded = drawing.cloneNode(true) as SVGSVGElement
            expanded.style.maxWidth = 'none'
            expanded.style.minWidth = '100%'
            expanded.style.height = 'auto'
            const root = host.shadowRoot ?? host.attachShadow({ mode: 'open' })
            root.replaceChildren(expanded)
          }}
        />
      </DialogContent>
    </Dialog>
  )
}

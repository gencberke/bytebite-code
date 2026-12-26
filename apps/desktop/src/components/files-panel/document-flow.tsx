import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from 'react'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { pageWidth, type DocumentPages } from './document-pages'
import type { PreviewLocation } from './files-view'

const gap = 12

// Uniform documents need no page table. Only visited pages with a different
// aspect ratio contribute to the offset of a later page.
function layout(
  count: number,
  ratios: Map<number, number>,
  space: { width: number; height: number },
  zoom: number,
  expanded: boolean
) {
  const inset = expanded ? 0 : gap
  const size = { width: Math.max(1, space.width - 2 * inset), height: Math.max(1, space.height - 2 * inset) }
  const base = ratios.values().next().value ?? 1.414
  const dimensions = (ratio: number) => {
    const width = pageWidth(size, ratio, zoom)
    return { width, height: Math.max(Math.ceil(size.height / 8), Math.round(width * ratio)) }
  }
  const typical = dimensions(base)
  const first = expanded ? Math.max(0, Math.round((size.height - typical.height) / 2)) : inset
  const exceptions = [...ratios].filter(([, ratio]) => ratio !== base).sort(([a], [b]) => a - b)
  let delta = 0
  const offsets = exceptions.map(([index, ratio]) => {
    delta += dimensions(ratio).height - typical.height
    return { index, delta }
  })
  const top = (index: number) => {
    let lo = 0,
      hi = offsets.length
    while (lo < hi) {
      const mid = Math.floor((lo + hi) / 2)
      if (offsets[mid]!.index < index) lo = mid + 1
      else hi = mid
    }
    return first + index * (typical.height + gap) + (offsets[lo - 1]?.delta ?? 0)
  }
  const at = (y: number) => {
    let lo = 0,
      hi = count
    while (lo + 1 < hi) {
      const mid = Math.floor((lo + hi) / 2)
      if (top(mid) <= y) lo = mid
      else hi = mid
    }
    return lo
  }
  const page = (index: number) => dimensions(ratios.get(index) ?? base)
  const last = page(count - 1)
  // Leave enough room to bring the final page up to the reading line.
  const tail = Math.min(space.height / 3, last.height / 2)
  const height = top(count - 1) + Math.max(last.height + inset, space.height - first - tail + gap)
  return { page, at, top, height, first, inset }
}

type Props = {
  pages: DocumentPages
  viewport: RefObject<HTMLDivElement | null>
  jump: RefObject<((index: number) => void) | null>
  location: PreviewLocation
  zoom: number
  expanded: boolean
  name: string
  onIndex: (index: number) => void
  ready: () => void
}

export function DocumentFlow({ pages, viewport, jump, location, zoom, expanded, name, onIndex, ready }: Props) {
  const [space, setSpace] = useState({ width: 0, height: 0 })
  const [ratios, setRatios] = useState(() => new Map<number, number>())
  const [range, setRange] = useState({ start: location.index, end: location.index })
  const record = useCallback((index: number, ratio: number) => {
    setRatios((previous) => {
      if (previous.get(index) === ratio || previous.values().next().value === ratio) return previous
      return new Map(previous).set(index, ratio)
    })
  }, [])
  useLayoutEffect(() => {
    const node = viewport.current!
    const measure = () => setSpace({ width: node.clientWidth, height: node.clientHeight })
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(node)
    return () => observer.disconnect()
  }, [viewport, expanded])
  const flow = useMemo(() => layout(pages.count, ratios, space, zoom, expanded), [pages, ratios, space, zoom, expanded])
  useLayoutEffect(() => {
    if (!space.width || !space.height) return
    const node = viewport.current!
    // Changing dialog size can clamp scrollTop before ResizeObserver fires.
    // Never save that transient offset using the previous page dimensions.
    const measured = () => space.width === node.clientWidth && space.height === node.clientHeight
    if (!measured()) return
    const sync = () => {
      if (!measured()) return
      const y = Math.max(0, node.scrollTop)
      const bottom = y > 0 && y + space.height >= flow.height - 1
      const anchor =
        bottom && flow.page(pages.count - 1).height <= space.height ? pages.count - 1 : flow.at(y + flow.first)
      location.index = anchor
      location.offset = Math.max(0, (y + flow.first - flow.top(anchor)) / (flow.page(anchor).height + gap))
      const readingLine = Math.min(space.height / 3, flow.page(anchor).height / 2)
      onIndex(bottom ? pages.count - 1 : flow.at(y + flow.first + readingLine))
      const start = Math.max(0, flow.at(y) - 1)
      const end = Math.min(pages.count - 1, flow.at(y + space.height) + 1)
      setRange((old) => (old.start === start && old.end === end ? old : { start, end }))
    }
    const position = (index: number, fraction: number) => {
      node.scrollTop = flow.top(index) - flow.first + Math.round(fraction * (flow.page(index).height + gap))
      sync()
    }
    position(location.index, location.offset ?? 0)
    jump.current = (index) => position(index, 0)
    node.addEventListener('scroll', sync, { passive: true })
    return () => {
      jump.current = null
      node.removeEventListener('scroll', sync)
    }
  }, [flow, space, viewport, jump, location, pages, onIndex])
  if (!space.width || !space.height) return null
  const visible = Array.from({ length: range.end - range.start + 1 }, (_, i) => range.start + i)
  const width = Math.max(space.width, ...visible.map((i) => flow.page(i).width + 2 * flow.inset))
  return (
    <div data-page-flow="" className="relative" style={{ height: flow.height, width, overflowAnchor: 'none' }}>
      {visible.map((index) => (
        <Page
          key={index}
          pages={pages}
          index={index}
          name={name}
          top={flow.top(index)}
          {...flow.page(index)}
          record={record}
          ready={ready}
        />
      ))}
    </div>
  )
}

function Page({
  pages,
  index,
  name,
  top,
  width,
  height,
  record,
  ready
}: Pick<Props, 'pages' | 'name' | 'ready'> & {
  index: number
  top: number
  width: number
  height: number
  record: (index: number, ratio: number) => void
}) {
  const host = useRef<HTMLDivElement>(null)
  const [shown, setShown] = useState(false)
  const [failed, setFailed] = useState(false)
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    const node = host.current!
    const abort = new AbortController()
    const { signal } = abort
    const draw = async () => {
      const ratio = await pages.aspect(index)
      signal.throwIfAborted()
      if (!Number.isFinite(ratio) || ratio <= 0 || ratio > 15) throw new Error('Invalid page size')
      record(index, ratio)
      await pages.draw(node, index, width, signal, ratio)
      if (!signal.aborted) {
        setFailed(false)
        setShown(true)
        ready()
      }
    }
    const timer = window.setTimeout(
      () =>
        void draw().catch(() => {
          if (!signal.aborted) {
            node.replaceChildren()
            setFailed(true)
            ready()
          }
        }),
      45
    )
    return () => {
      window.clearTimeout(timer)
      abort.abort()
    }
  }, [index, pages, width, record, ready, attempt])
  return (
    <div
      role="group"
      data-document-page={index + 1}
      aria-label={name + ' ' + (index + 1)}
      aria-busy={!shown && !failed}
      className="absolute inset-x-0 mx-auto overflow-hidden"
      style={{ top, width, height }}
    >
      <div ref={host} className="relative" />
      {failed ? (
        <div
          role="status"
          className="absolute inset-0 flex items-center justify-center gap-2 text-xs text-muted-foreground"
        >
          Could not display {name.toLowerCase()} {index + 1}.
          <Button
            size="xs"
            variant="ghost"
            onClick={() => {
              setFailed(false)
              setShown(false)
              setAttempt((n) => n + 1)
            }}
          >
            Retry
          </Button>
        </div>
      ) : (
        !shown && (
          <div className="absolute inset-0 grid place-items-center text-muted-foreground">
            <PendingIcon />
          </div>
        )
      )}
    </div>
  )
}

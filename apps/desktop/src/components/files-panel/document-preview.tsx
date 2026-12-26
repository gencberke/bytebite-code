import { useCallback, useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ChevronLeftMdIcon, ChevronRightMdIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { PendingIcon } from '@/components/ui/pending-icon'
import type { DocumentView, ReadDocumentRange } from './files-view'
import { openDocument, type DocumentPages } from './document-pages'

import { DocumentFlow } from './document-flow'

const chunk = 1024 * 1024

export function DocumentPreview({
  view,
  sessionId,
  path,
  readRange,
  retry,
  expanded,
  showTools
}: {
  expanded: boolean
  showTools: boolean
  view: DocumentView
  sessionId: string
  path: string
  readRange?: ReadDocumentRange
  retry?: () => void
}) {
  const { location, format, size } = view
  const sheet = format === 'xlsx'
  const limit = format === 'pdf' ? 256 : 32
  const tooLarge = size > limit * chunk
  const [index, setIndex] = useState(location.index)
  const [zoom, setZoom] = useState(location.zoom)
  const [pages, setPages] = useState<DocumentPages>()
  const [attempt, setAttempt] = useState(0)
  const [failed, setFailed] = useState(false)
  const [loading, setLoading] = useState(true)
  const jump = useRef<((page: number) => void) | null>(null)
  const ready = useCallback(() => setLoading(false), [])
  const host = useRef<HTMLDivElement>(null)
  const viewport = useRef<HTMLDivElement>(null)
  const pageName = format === 'pptx' ? 'Slide' : 'Page'

  useEffect(() => {
    if (tooLarge || failed) return
    const node = host.current ?? viewport.current!
    const abort = new AbortController()
    const { signal } = abort
    const fail = () => {
      if (!signal.aborted) setFailed(true)
    }
    const read = async (start: number, end: number) => {
      if (!readRange || start < 0 || end > size || start >= end) throw new Error()
      const result = end - start > chunk ? new Uint8Array(end - start) : undefined
      for (let offset = start; offset < end; offset += chunk) {
        signal.throwIfAborted()
        const length = Math.min(chunk, end - offset)
        const data = await readRange(sessionId, path, location.revision, offset, length)
        signal.throwIfAborted()
        if (data.byteLength !== length) throw new Error()
        if (!result) return new Uint8Array(data)
        result.set(new Uint8Array(data), offset - start)
      }
      return result!
    }
    void openDocument({ kind: 'preview', location, format, size }, node, read, signal, fail)
      .then((book) => {
        if (signal.aborted) return
        if (book && !book.count) return fail()
        setPages(book)
        if (!book) setLoading(false)
      })
      .catch(fail)
    return () => {
      abort.abort()
      if (sheet) node.replaceChildren()
    }
  }, [location, format, size, readRange, sessionId, path, attempt, failed, tooLarge, sheet])

  const go = (next: number) => {
    if (pages && Number.isInteger(next) && next >= 0 && next < pages.count) jump.current?.(next)
  }
  const scale = (value: number) => {
    location.zoom = value
    setZoom(value)
  }
  if (tooLarge || failed)
    return (
      <div
        role="status"
        className="flex h-full flex-col items-center justify-center gap-3 p-4 text-center text-row text-muted-foreground"
      >
        {tooLarge
          ? `This document exceeds the ${limit} MiB preview limit.`
          : 'Could not display this document. It may have changed, be protected or use an unsupported format.'}
        {!tooLarge && (
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              retry?.()
              setPages(undefined)
              setLoading(true)
              setFailed(false)
              setAttempt(attempt + 1)
            }}
          >
            Retry
          </Button>
        )}
      </div>
    )
  return (
    <div
      data-slot="document-preview"
      aria-busy={loading}
      onKeyDown={(event) => {
        if (!pages || event.target instanceof HTMLInputElement || event.metaKey || event.ctrlKey || event.altKey) return
        if (zoom <= 1 && (event.key === 'ArrowLeft' || event.key === 'PageUp')) go(index - 1)
        else if (zoom <= 1 && (event.key === 'ArrowRight' || event.key === 'PageDown')) go(index + 1)
        else if (event.key === '+' || event.key === '=') scale(Math.min(3, zoom + 0.25))
        else if (event.key === '-') scale(Math.max(0.5, zoom - 0.25))
        else if (event.key === '0') scale(1)
        else return
        event.preventDefault()
        event.stopPropagation()
      }}
      className="relative flex size-full flex-col"
    >
      {pages && (
        <div
          className={
            expanded
              ? `absolute -bottom-9 left-1/2 z-10 flex -translate-x-1/2 items-center gap-1 rounded-full bg-background/95 px-2 py-1 text-xs tabular-nums transition-opacity hover:opacity-100 focus-within:opacity-100 motion-reduce:transition-none ${showTools ? '' : 'can-hover:opacity-0'}`
              : 'flex shrink-0 flex-wrap items-center justify-center gap-1 px-1 py-1 text-xs tabular-nums'
          }
        >
          <IconButton
            size="xs"
            label={`Previous ${pageName.toLowerCase()}`}
            disabled={index === 0}
            onClick={() => go(index - 1)}
          >
            <ChevronLeftMdIcon />
          </IconButton>
          <Input
            key={index}
            variant="plain"
            aria-label={pageName}
            inputMode="numeric"
            className="h-control-xs w-10 text-center text-xs"
            defaultValue={index + 1}
            onKeyDown={(event) => {
              if (event.key === 'Escape') {
                event.stopPropagation()
                event.preventDefault()
                event.currentTarget.value = String(index + 1)
                viewport.current?.focus()
              } else if (event.key === 'Enter') event.currentTarget.blur()
            }}
            onBlur={(event) => {
              if (event.currentTarget.value !== String(index + 1)) go(Number(event.currentTarget.value) - 1)
              event.currentTarget.value = String(index + 1)
            }}
          />
          <span className="text-muted-foreground">/ {pages.count}</span>
          <IconButton
            size="xs"
            label={`Next ${pageName.toLowerCase()}`}
            disabled={index + 1 >= pages.count}
            onClick={() => go(index + 1)}
          >
            <ChevronRightMdIcon />
          </IconButton>
          <Button
            size="xs"
            variant="ghost"
            aria-label="Zoom out"
            disabled={zoom <= 0.5}
            onClick={() => scale(zoom - 0.25)}
          >
            −
          </Button>
          <Button size="xs" variant="ghost" aria-label="Fit page" onClick={() => scale(1)}>
            {Math.round(zoom * 100)}%
          </Button>
          <Button
            size="xs"
            variant="ghost"
            aria-label="Zoom in"
            disabled={zoom >= 3}
            onClick={() => scale(zoom + 0.25)}
          >
            +
          </Button>
        </div>
      )}
      <div
        ref={viewport}
        data-page-viewport=""
        tabIndex={sheet ? undefined : expanded ? -1 : 0}
        onClick={(event) => {
          if (
            expanded &&
            !sheet &&
            (event.target === event.currentTarget || (event.target as HTMLElement).hasAttribute('data-page-flow'))
          )
            event.currentTarget.closest('dialog')?.close()
        }}
        className={
          sheet
            ? 'min-h-0 flex-1 overflow-hidden'
            : expanded
              ? // ui-check-ignore bare-outline-none: the dialog directs keys to this non-tabbable viewport on entry. Tab moves to the visible controls with their own focus rings.
                'min-h-0 flex-1 overflow-auto overscroll-contain outline-none'
              : 'min-h-0 flex-1 overflow-auto overscroll-contain bg-inset focus-ring-inset'
        }
      >
        {sheet ? (
          <div ref={host} className="relative size-full" />
        ) : (
          pages && (
            <DocumentFlow
              pages={pages}
              viewport={viewport}
              jump={jump}
              location={location}
              zoom={zoom}
              expanded={expanded}
              name={pageName}
              onIndex={setIndex}
              ready={ready}
            />
          )
        )}
      </div>
      {loading && !pages && (
        <div
          role="status"
          className="pointer-events-none absolute inset-0 flex items-center justify-center gap-2 text-xs text-muted-foreground"
        >
          <PendingIcon />
          Loading document
        </div>
      )}
      {format !== 'pdf' && !expanded && (
        <p className="shrink-0 px-3 py-1 text-center text-xs text-muted-foreground">
          Preview · Layout may differ from Office
        </p>
      )}
    </div>
  )
}

import { createContext, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { CodeSquareSlashIcon, GlobeIcon, XIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { fileNameOf } from '@/lib/path-names'
import { BlockHeader } from './block-header'
import { OpenFileContext } from './file-reference'
import { clearStarting, pageStarted, pageStarting, stoppedTheApp } from './page-start-guard'

type PageFailure = 'tooLarge' | 'missing' | 'unavailable'
export type OpenedPage = { kind: 'ready'; url: string } | { kind: PageFailure }
/** Reads a workspace page once and gives the address its isolated frame loads. Absent: links stay links. */
export const OpenPageContext = createContext<((path: string) => Promise<OpenedPage>) | undefined>(undefined)

export const PageScopeContext = createContext<string | undefined>(undefined)

/** True when a narrow split pane covers the conversation with its side panel. */
export const ConversationCoveredContext = createContext(false)

const failures: Record<PageFailure, string> = {
  tooLarge: 'Too large to preview',
  missing: 'File not found',
  unavailable: 'Preview unavailable'
}

/** True within one screen of the conversation's visible part, so a page is ready as it scrolls in. */
function useWithinAScreen() {
  const ref = useRef<HTMLDivElement>(null)
  const [near, setNear] = useState(typeof IntersectionObserver === 'undefined')
  useEffect(() => {
    if (!ref.current || typeof IntersectionObserver === 'undefined') return
    // A margin only widens the observer's own root, and the conversation scrolls inside the window.
    let root = ref.current.parentElement
    while (root && !/auto|scroll/.test(getComputedStyle(root).overflowY)) root = root.parentElement
    const observer = new IntersectionObserver((entries) => setNear(entries.at(-1)!.isIntersecting), {
      root,
      rootMargin: '100% 0px'
    })
    observer.observe(ref.current)
    return () => observer.disconnect()
  }, [])
  return [ref, near] as const
}

/**
 * A linked HTML page the agent made, live in the reply. It is read as it comes within a screen
 * of view and released, with everything it was running, once further away. Expanding shows the
 * same running page over the window: the frame never moves in the document, which would reload it.
 */
export function ChatPage({
  path,
  children,
  fill,
  onEscape
}: {
  path: string
  children: ReactNode
  fill?: boolean
  onEscape?: () => void
}) {
  const scope = useContext(PageScopeContext)
  const id = scope ? JSON.stringify([scope, path]) : path
  return (
    <PagePreview key={id} id={id} path={path} fill={fill} onEscape={onEscape}>
      {children}
    </PagePreview>
  )
}

function PagePreview({
  id,
  path,
  children,
  fill,
  onEscape
}: {
  onEscape?: () => void
  fill?: boolean
  id: string
  path: string
  children: ReactNode
}) {
  const openPage = useContext(OpenPageContext)
  const openFile = useContext(OpenFileContext)
  const covered = useContext(ConversationCoveredContext)
  const [slot, near] = useWithinAScreen()
  const dialog = useRef<HTMLDialogElement>(null)
  const frame = useRef<HTMLIFrameElement>(null)
  const expandButton = useRef<HTMLButtonElement>(null)
  const shouldRestoreFocus = useRef(false)
  const [held, setHeld] = useState(() => stoppedTheApp(id, path))
  const [attempt, setAttempt] = useState(0)
  const [page, setPage] = useState<OpenedPage>()
  const [shown, setShown] = useState(false)
  const [expanded, setExpanded] = useState(false)
  const failure = page && page.kind !== 'ready' ? page.kind : undefined
  const url = page?.kind === 'ready' ? page.url : undefined
  const wanted = (near || expanded) && !held && (!covered || expanded)

  useEffect(() => {
    if (!wanted || !openPage || failure) return
    let marked = false
    let current = true
    void openPage(path)
      .catch((): OpenedPage => ({ kind: 'unavailable' }))
      .then((opened) => {
        if (!current) return
        if (opened.kind === 'ready') {
          marked = true
          pageStarting(id)
        }
        setPage(opened)
      })
    return () => {
      current = false
      if (marked) clearStarting(id)
      setShown(false)
      // A failure stays named; only a running page is released.
      setPage((page) => (page?.kind === 'ready' ? undefined : page))
    }
  }, [wanted, openPage, path, attempt, id, failure])

  useEffect(() => {
    if (!shown || !url || !wanted) return
    const settled = setTimeout(() => pageStarted(id, path), 1000)
    return () => clearTimeout(settled)
  }, [shown, path, id, url, wanted])

  // Keys pressed inside the frame never reach this window; the host has the page report Escape.
  useLayoutEffect(() => {
    if (!url) return
    const receive = ({ source, data }: MessageEvent) => {
      if (!source || source !== frame.current?.contentWindow) return
      if (data === 'page-preview:expired') {
        if (dialog.current?.open) dialog.current.close()
        setPage({ kind: 'unavailable' })
      } else if (data === 'page-preview:escape') {
        if (dialog.current?.open) dialog.current.close()
        else onEscape?.()
      }
    }
    window.addEventListener('message', receive)
    return () => window.removeEventListener('message', receive)
  }, [url, onEscape])

  useLayoutEffect(() => {
    if (!expanded && shouldRestoreFocus.current) {
      shouldRestoreFocus.current = false
      expandButton.current?.focus()
    }
  }, [expanded])

  function activate() {
    if (held) setHeld(false)
    else if (failure) {
      setPage(undefined)
      setAttempt(attempt + 1)
    } else if (!expanded) {
      shouldRestoreFocus.current = true
      dialog.current?.showModal()
      setExpanded(true)
    }
  }

  const name = fileNameOf(path)
  const action = held ? 'Run' : failure ? 'Retry' : 'Expand'
  return (
    // The slot keeps its height while the page is released or expanded, so the reply never jumps.
    <div
      ref={slot}
      data-slot="chat-page"
      className={
        fill
          ? 'min-h-0 flex-1'
          : cn('my-3 first:mt-0 last:mb-0', !held && !failure && 'h-120 max-h-[calc(100dvh-14rem)]')
      }
    >
      <dialog
        ref={dialog}
        role={expanded ? 'dialog' : 'group'}
        aria-modal={expanded || undefined}
        data-slot={expanded ? 'dialog-content' : undefined}
        aria-label={name}
        onClose={() => setExpanded(false)}
        onKeyDown={(event) => expanded && event.stopPropagation()}
        className={cn(
          'm-0 flex max-h-none max-w-none flex-col overflow-hidden p-0 text-chat-foreground',
          expanded
            ? 'fixed inset-4 size-auto rounded-xl bg-popover shadow-floating backdrop:bg-scrim'
            : fill
              ? 'static size-full border-0'
              : 'surface-inset static size-full'
        )}
      >
        {(!fill || held || failure) && (
          <BlockHeader
            icon={<GlobeIcon size={14} />}
            actions={
              <>
                {openFile && !expanded && (
                  <IconButton
                    size="xs"
                    label={`Open source of ${name}`}
                    tooltip="Open source"
                    onClick={() => openFile.open({ path })}
                  >
                    <CodeSquareSlashIcon />
                  </IconButton>
                )}
                {expanded ? (
                  <IconButton size="xs" label="Close" onClick={() => dialog.current?.close()}>
                    <XIcon />
                  </IconButton>
                ) : (
                  <Button
                    ref={expandButton}
                    variant="ghost"
                    size="xs"
                    aria-label={`${action} ${name}`}
                    onClick={activate}
                  >
                    {action}
                  </Button>
                )}
              </>
            }
          >
            <OpenFileContext.Provider value={expanded ? undefined : { destination: 'preview', open: activate }}>
              {children}
            </OpenFileContext.Provider>
            <span role="status" className="ml-2 font-normal">
              {held ? 'Stopped the app last time' : failure ? failures[failure] : ''}
            </span>
          </BlockHeader>
        )}
        {!held && !failure && (
          <div className={cn('min-h-0 flex-1', !fill && 'px-1 pb-1')}>
            {url && (
              <iframe
                title={name}
                ref={frame}
                src={url}
                sandbox="allow-scripts"
                referrerPolicy="no-referrer"
                onLoad={() => setShown(true)}
                // ui-check-ignore raw-color: a page without its own background expects a browser's white canvas
                className={cn('size-full bg-white', !fill && 'rounded-md', !shown && 'opacity-0')}
              />
            )}
          </div>
        )}
      </dialog>
    </div>
  )
}

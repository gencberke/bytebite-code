import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog'
import { IconButton } from '@/components/ui/icon-button'
import { CodeSquareSlashIcon, GlobeIcon } from '@/components/ui/icons'
import { fileNameOf } from '@/lib/path-names'
import { BlockHeader } from './block-header'
import { OpenFileContext } from './file-reference'

type PageFailure = 'tooLarge' | 'missing' | 'unavailable'
export type OpenedPage = { kind: 'ready'; url: string } | { kind: PageFailure }
/** Reads a workspace page once and gives the address its isolated frame loads. Absent: links stay links. */
export const OpenPageContext = createContext<((path: string) => Promise<OpenedPage>) | undefined>(undefined)

// The page asked for last wins across cards, so only one window opens.
let latest: object | undefined

const failures: Record<PageFailure, string> = {
  tooLarge: 'Too large to preview',
  missing: 'File not found',
  unavailable: 'Preview unavailable'
}

/**
 * A linked HTML page the agent made. Nothing is read until the reader opens it, and closing the
 * window releases the page with everything it was running. The link opens the page too; its
 * source keeps the reader's own file destination.
 */
export function ChatPage({ path, children }: { path: string; children: ReactNode }) {
  const openPage = useContext(OpenPageContext)
  const openFile = useContext(OpenFileContext)
  const button = useRef<HTMLButtonElement>(null)
  const frame = useRef<HTMLIFrameElement>(null)
  const request = useRef<object>(undefined)
  const [opening, setOpening] = useState(false)
  const [page, setPage] = useState<OpenedPage>()
  useEffect(
    () => () => {
      request.current = undefined
    },
    [path]
  )

  // Keys pressed inside the frame never reach this window; the host has the page report Escape.
  const url = page?.kind === 'ready' ? page.url : undefined
  useEffect(() => {
    if (!url) return
    const close = ({ source, data }: MessageEvent) => {
      if (data === 'page-preview:escape' && source && source === frame.current?.contentWindow) setPage(undefined)
    }
    window.addEventListener('message', close)
    return () => window.removeEventListener('message', close)
  }, [url])

  async function open() {
    if (!openPage || opening) return
    const current = (latest = request.current = {})
    setOpening(true)
    setPage(undefined)
    const opened = await openPage(path).catch((): OpenedPage => ({ kind: 'unavailable' }))
    if (request.current !== current) return
    setOpening(false)
    if (latest === current) setPage(opened)
  }

  const name = fileNameOf(path)
  return (
    <div data-slot="chat-page" className="surface-inset my-3 overflow-hidden first:mt-0 last:mb-0">
      <BlockHeader
        icon={<GlobeIcon size={14} />}
        actions={
          <>
            {openFile && (
              <IconButton
                size="xs"
                label={`Open source of ${name}`}
                tooltip="Open source"
                onClick={() => openFile.open({ path })}
              >
                <CodeSquareSlashIcon />
              </IconButton>
            )}
            <Button
              ref={button}
              variant="ghost"
              size="xs"
              aria-label={`Open preview of ${name}`}
              aria-busy={opening}
              className={opening ? 'opacity-50' : undefined}
              onClick={() => void open()}
            >
              Open preview
            </Button>
          </>
        }
      >
        Page
        <span role="status" className="ml-2 font-normal">
          {page && page.kind !== 'ready' ? failures[page.kind] : ''}
        </span>
      </BlockHeader>
      <div className="px-3 pb-3">
        <OpenFileContext.Provider value={{ destination: 'preview', open: () => void open() }}>
          {children}
        </OpenFileContext.Provider>
      </div>
      {url && (
        <Dialog open onOpenChange={(next) => !next && setPage(undefined)}>
          <DialogContent
            className="h-[calc(100dvh-2rem)] grid-rows-[auto_minmax(0,1fr)] p-4 sm:max-w-[calc(100%-2rem)]"
            onOpenAutoFocus={(event) => {
              // Start on the window itself, so Escape closes it until the reader enters the page.
              event.preventDefault()
              if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus()
            }}
            onCloseAutoFocus={(event) => {
              event.preventDefault()
              button.current?.focus()
            }}
          >
            <div className="flex min-w-0 items-baseline gap-3 border-b pr-8 pb-3">
              <DialogTitle className="max-w-1/2 shrink-0 truncate">{name}</DialogTitle>
              <DialogDescription className="min-w-0 truncate font-mono text-xs" title={path}>
                {path}
              </DialogDescription>
            </div>
            <iframe
              title={name}
              ref={frame}
              src={url}
              sandbox="allow-scripts"
              referrerPolicy="no-referrer"
              // ui-check-ignore raw-color: a page without its own background expects a browser's white canvas
              className="size-full rounded-lg bg-white"
            />
          </DialogContent>
        </Dialog>
      )}
    </div>
  )
}

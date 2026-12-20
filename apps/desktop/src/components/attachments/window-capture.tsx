import { useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { Switch } from '@/components/ui/switch'
import type { CaptureSession, DraftWindowCapture, WindowCaptureView } from './window-capture-view'

type CaptureProps =
  | {
      view: WindowCaptureView
      currentSession: CaptureSession
      onAdd(value: DraftWindowCapture): void
      onDiscard(): void
      showTextInitially?: boolean
    }
  | { view: DraftWindowCapture; onClose(): void }

/** Pending GEN-83 proposal. Every new preview starts with app text excluded. */
export function WindowCapture(props: CaptureProps) {
  return <CapturePreview key={JSON.stringify([props.view.id, props.view.session.id])} {...props} />
}

function CapturePreview(props: CaptureProps) {
  const { view } = props
  const inspecting = 'onClose' in props
  const close = inspecting ? props.onClose : props.onDiscard
  const switched = !inspecting && props.currentSession.id !== view.session.id
  const [image, setImage] = useState<'loading' | 'ready' | 'failed'>('loading')
  const canAttach = !!view.imageUrl && image === 'ready' && !switched
  const [zoomed, setZoomed] = useState(false)
  const [includeText, setIncludeText] = useState(false)
  const [showText, setShowText] = useState(inspecting || !!props.showTextInitially)
  const opener = useRef<HTMLElement | null>(null)
  const panel = useId()
  const help = useId()
  const available = !!view.imageUrl && image === 'ready' && !!view.appText

  function add() {
    if (inspecting || !canAttach || !view.imageUrl) return
    const { appText, appTextTruncated, ...image } = view
    props.onAdd({ ...image, imageUrl: view.imageUrl, ...(includeText && appText ? { appText, appTextTruncated } : {}) })
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent
        showCloseButton={false}
        onOpenAutoFocus={() => {
          opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
        }}
        onCloseAutoFocus={(event) => {
          // Capture can open without a DialogTrigger. Adding it may remove the opener.
          if (opener.current?.isConnected && document.activeElement === document.body) {
            event.preventDefault()
            opener.current.focus({ preventScroll: true })
          }
        }}
        className="max-h-[calc(100dvh-2rem)] flex flex-col overflow-y-auto sm:max-w-2xl"
      >
        <DialogHeader className="shrink-0">
          <DialogTitle>{inspecting ? 'Window in draft' : 'Review window capture'}</DialogTitle>
          <DialogDescription className="break-words">
            {view.app} · {view.title} · {view.timeLabel}
          </DialogDescription>
        </DialogHeader>

        <div className="flex min-h-0 flex-col gap-4 overflow-y-auto">
          {view.imageUrl && image !== 'failed' ? (
            <div className="surface-inset shrink-0 overflow-hidden">
              <div
                aria-hidden="true"
                className="relative flex h-bar-sm items-center justify-center px-12 text-xs text-muted-foreground"
              >
                <span className="absolute left-3 flex gap-1">
                  <span className="size-2 rounded-full bg-border" />
                  <span className="size-2 rounded-full bg-border" />
                  <span className="size-2 rounded-full bg-border" />
                </span>
                <span className="truncate">{view.title}</span>
              </div>
              <div className="max-h-96 overflow-auto">
                <Button
                  variant="ghost"
                  type="button"
                  className={
                    zoomed
                      ? 'focus-ring-inset block h-auto p-0 w-max cursor-zoom-out'
                      : 'focus-ring-inset block h-auto p-0 w-full cursor-zoom-in'
                  }
                  aria-label={zoomed ? 'Fit window to preview' : 'Inspect window at full size'}
                  onClick={() => setZoomed(!zoomed)}
                >
                  <img
                    className={zoomed ? 'max-w-none' : 'max-h-96 w-full object-contain'}
                    src={view.imageUrl}
                    onLoad={() => setImage('ready')}
                    onError={() => setImage('failed')}
                    alt={`Full ${view.app} window showing ${view.title}`}
                  />
                </Button>
              </div>
            </div>
          ) : (
            <p role="alert" className="surface-inset p-4 text-sm">
              The window is unavailable. Discard this preview and choose a window again.
            </p>
          )}

          {view.imageUrl && image === 'ready' && (
            <div className="flex flex-col gap-2">
              {inspecting ? (
                <p className="text-sm">{available ? 'Included app text' : 'App text excluded'}</p>
              ) : (
                <div className="flex items-center gap-3">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-medium">Include app text</span>
                      {available && (
                        <Button
                          size="2xs"
                          variant="ghost"
                          aria-controls={panel}
                          aria-expanded={showText}
                          onClick={() => setShowText(!showText)}
                        >
                          {showText ? 'Hide text' : 'Show text'}
                        </Button>
                      )}
                    </div>
                    <p id={help} className="text-xs text-muted-foreground">
                      {available
                        ? 'App text may contain details outside the image.'
                        : 'App text is unavailable for this window. The capture can be added without text.'}
                    </p>
                  </div>
                  <Switch
                    aria-label="Include app text"
                    aria-describedby={help}
                    checked={available && includeText}
                    disabled={!available || switched}
                    onCheckedChange={setIncludeText}
                  />
                </div>
              )}
              {available && view.appTextTruncated && (
                <p role="status" className="text-xs text-muted-foreground">
                  App text is truncated. Only the text shown here is available.
                </p>
              )}
              {available && (
                <pre
                  id={panel}
                  hidden={!showText}
                  tabIndex={0}
                  aria-label="App text"
                  className="surface-inset max-h-40 overflow-auto p-3 font-mono text-chat-code whitespace-pre-wrap break-words focus-ring-inset"
                >
                  {view.appText}
                </pre>
              )}
            </div>
          )}
        </div>
        <div className="flex shrink-0 flex-col gap-1">
          <p className="break-words text-sm">
            <span className="text-muted-foreground">Session · </span>
            {view.session.title}
          </p>
          {switched ? (
            <p role="alert" className="text-xs text-destructive">
              You switched to {props.currentSession.title}. Discard this capture and start again in that Session.
            </p>
          ) : canAttach ? (
            <p role="status" className="text-xs text-muted-foreground">
              {available && (inspecting || includeText)
                ? 'Send shares the image, app name, window title and app text.'
                : 'Send shares the image, app name and window title.'}{' '}
              Capture time stays local.
            </p>
          ) : null}
        </div>
        <DialogFooter className="shrink-0 flex-row justify-end">
          {inspecting ? (
            <Button onClick={close}>Close</Button>
          ) : (
            <>
              <Button variant="ghost" onClick={close}>
                Discard
              </Button>
              <Button disabled={!canAttach} onClick={add}>
                Add to draft
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

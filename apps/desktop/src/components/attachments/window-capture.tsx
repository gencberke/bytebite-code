import { useId, useState } from 'react'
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
  const [includeText, setIncludeText] = useState(false)
  const [showText, setShowText] = useState(inspecting || !!props.showTextInitially)
  const panel = useId()
  const help = useId()
  const available = !!view.imageUrl && image === 'ready' && !!view.appText

  function add() {
    if (inspecting || !canAttach || !view.imageUrl) return
    const { appText, ...image } = view
    props.onAdd({ ...image, imageUrl: view.imageUrl, ...(includeText && appText ? { appText } : {}) })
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
        className="max-h-[calc(100dvh-2rem)] auto-rows-max grid-cols-1 overflow-y-auto sm:max-w-2xl"
      >
        <DialogHeader>
          <DialogTitle>{inspecting ? 'Window in draft' : 'Review window capture'}</DialogTitle>
          <DialogDescription className="break-words">
            {view.app} · {view.title} · {view.timeLabel}
          </DialogDescription>
        </DialogHeader>

        {view.imageUrl && image !== 'failed' ? (
          <div className="surface-inset overflow-hidden">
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
            <img
              className="max-h-96 w-full object-contain"
              src={view.imageUrl}
              onLoad={() => setImage('ready')}
              onError={() => setImage('failed')}
              alt={`Full ${view.app} window showing ${view.title}`}
            />
          </div>
        ) : (
          <p role="alert" className="surface-inset p-4 text-sm">
            The window is unavailable. Discard this preview and choose a window again.
          </p>
        )}

        {view.imageUrl && image === 'ready' && (
          <div className="flex flex-col gap-2">
            {inspecting ? (
              <p className="text-sm">{available ? 'Included app text' : 'Image only · App text excluded'}</p>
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
                      : 'App text is unavailable for this window. Only the image can be added.'}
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

        <div className="flex flex-col gap-1">
          <p className="break-words text-sm">
            <span className="text-muted-foreground">Session · </span>
            {view.session.title}
          </p>
          {switched ? (
            <p role="alert" className="text-xs text-destructive">
              You switched to {props.currentSession.title}. Discard this capture and start again in that Session.
            </p>
          ) : !inspecting && canAttach ? (
            <p role="status" className="text-xs text-muted-foreground">
              {available && includeText ? 'Image and app text' : 'Image only'} · Nothing is sent until you send the
              message.
            </p>
          ) : null}
        </div>
        <DialogFooter>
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

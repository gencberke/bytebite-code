import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ChatIcon, ImageSquareIcon, SearchIcon, XIcon } from '@/components/ui/icons'
import { Switch } from '@/components/ui/switch'
import { cn } from '@/lib/class-names'
import type { DraftWindowCapture } from './window-capture-view'

/** Gallery only. Inspecting the available text never opts the user into attaching it. */
export function CapturePreview({
  layout,
  view,
  onClose
}: {
  layout: 'dialog' | 'local' | 'panel'
  view: DraftWindowCapture
  onClose(summary?: string): void
}) {
  const [image, setImage] = useState<'loading' | 'ready' | 'failed'>('loading')
  const [include, setInclude] = useState(false)
  const [reading, setReading] = useState(false)
  const [zoom, setZoom] = useState(false)
  const local = layout === 'local'
  const panel = layout === 'panel'
  const ready = image === 'ready'
  const preview = (
    <div
      className={cn(
        'relative min-h-0 min-w-0 overflow-hidden rounded-md bg-muted',
        local ? 'h-40 sm:h-52' : panel ? 'h-64 max-h-[calc(100dvh-20rem)] w-full' : 'h-80 max-h-[calc(100dvh-19rem)]'
      )}
    >
      <div className="absolute inset-0 overflow-auto" hidden={reading}>
        {image === 'failed' ? (
          <p className="p-3 text-row" role="alert">
            Window unavailable. Discard this capture and try again.
          </p>
        ) : (
          <Button
            type="button"
            variant="ghost"
            aria-label={zoom ? 'Fit window' : 'Zoom in'}
            disabled={!ready}
            className={cn(
              'focus-ring-inset block rounded-none p-0',
              zoom ? 'h-auto w-max cursor-zoom-out' : 'size-full cursor-zoom-in'
            )}
            onClick={() => setZoom(!zoom)}
          >
            <img
              alt={view.app + ' window showing ' + view.title}
              src={view.imageUrl}
              onLoad={() => setImage('ready')}
              onError={() => setImage('failed')}
              className={zoom ? 'max-w-none' : 'size-full object-contain'}
            />
          </Button>
        )}
      </div>
      {reading && (
        <pre
          tabIndex={0}
          aria-label="App text"
          className="focus-ring-inset absolute inset-0 overflow-auto p-3 font-mono text-chat-code whitespace-pre-wrap break-words"
        >
          {view.appText}
        </pre>
      )}
    </div>
  )
  const options = (
    <div className="flex min-w-0 flex-col gap-1.5">
      <div className="flex items-center gap-2">
        <label className="flex items-center gap-2 text-row">
          <Switch size="sm" checked={include} onCheckedChange={setInclude} disabled={!ready || !view.appText} />
          Include app text
        </label>
        <Button
          className="ml-auto"
          variant="ghost"
          size="xs"
          disabled={!ready || !view.appText}
          aria-pressed={reading}
          onClick={() => {
            setReading(!reading)
            setZoom(false)
          }}
        >
          {reading ? 'Show image' : 'View text'}
        </Button>
      </div>
      <p className="text-xs text-muted-foreground">
        {view.appText ? 'Text can include details outside the image.' : 'App text is unavailable.'}
      </p>
    </div>
  )
  const title = (
    <div className="flex min-w-0 items-center gap-2">
      {!local && <ImageSquareIcon aria-hidden className="size-5 shrink-0 text-muted-foreground" />}
      <div className="min-w-0 flex-1">
        <h2 title={view.title} className="truncate text-sm font-medium">
          {view.title}
        </h2>
        <p title="Capture time stays local" className="truncate text-xs text-muted-foreground">
          {view.app} · {view.timeLabel}
        </p>
      </div>
      <Button size="xs" variant="ghost" className="w-16" disabled={!ready || reading} onClick={() => setZoom(!zoom)}>
        <SearchIcon />
        {zoom ? 'Fit' : 'Zoom'}
      </Button>
      {!local && (
        <IconButton size="xs" label="Discard capture" onClick={() => onClose()}>
          <XIcon />
        </IconButton>
      )}
    </div>
  )
  const destination = (
    <div className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
      <ChatIcon aria-hidden className="size-3.5 shrink-0" />
      <span className="truncate" title={view.session.title}>
        {view.session.title}
      </span>
    </div>
  )
  return (
    <>
      <div
        className={cn(
          'min-h-0 overflow-auto',
          local ? 'grid items-center gap-4 p-3 sm:grid-cols-2' : 'flex flex-col gap-4 p-4',
          panel && 'flex-1'
        )}
      >
        {local ? (
          <>
            {preview}
            <div className="flex min-w-0 flex-col gap-4">
              {title}
              {options}
            </div>
          </>
        ) : (
          <>
            {title}
            <div className="shrink-0">{preview}</div>
            {options}
          </>
        )}
      </div>
      <footer
        className={cn(
          'flex shrink-0 flex-wrap items-center justify-end gap-2 border-t',
          local ? 'px-3 py-2' : 'px-4 py-3'
        )}
      >
        <div className={cn('mr-auto min-w-0 space-y-1', panel ? 'w-full pb-2' : 'flex-1 basis-48')}>
          {destination}
          <p className="text-xs text-muted-foreground" role="status">
            {include ? 'On send · Image, app, title and text' : 'On send · Image, app and title'}
          </p>
        </div>
        <Button size="sm" variant="ghost" onClick={() => onClose()}>
          Discard
        </Button>
        <Button
          size="sm"
          disabled={!ready}
          onClick={() => onClose(include ? 'Sample draft · Image and app text' : 'Sample draft · Image only')}
        >
          Add to draft
        </Button>
      </footer>
    </>
  )
}

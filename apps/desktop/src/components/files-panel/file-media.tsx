import { useLayoutEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { claimPlayback, releasePlayback } from '@/components/session-timeline/chat-audio'
import type { PreviewLocation } from './files-view'

export function FileMedia({
  video,
  name,
  src,
  location,
  retry
}: {
  video: boolean
  name: string
  src: string
  location: PreviewLocation
  retry?: () => void
}) {
  const ref = useRef<HTMLVideoElement>(null)
  const [failed, setFailed] = useState(false)
  useLayoutEffect(() => {
    const element = ref.current!
    if (!element.hasAttribute('src')) element.src = src
    return () => {
      if (element.currentTime > 0) location.index = element.ended ? 0 : element.currentTime
      releasePlayback(element)
      element.removeAttribute('src')
      element.load()
    }
  }, [location, src])
  const Player = video ? 'video' : 'audio'
  return (
    <div className="flex size-full flex-col items-center justify-center gap-3 p-3">
      <Player
        ref={ref}
        aria-label={name}
        controls
        playsInline
        preload="metadata"
        src={src}
        className={video ? 'min-h-0 w-full flex-1 object-contain' : 'w-full max-w-lg'}
        onPlay={(event) => claimPlayback(event.currentTarget)}
        onLoadedMetadata={(event) => {
          const element = event.currentTarget
          if (location.index > 0 && location.index < element.duration) element.currentTime = location.index
        }}
        onError={() => setFailed(true)}
      />
      {failed && (
        <div role="status" className="flex flex-wrap items-center justify-center gap-2 text-xs text-muted-foreground">
          Can’t play this file. Check the format or reload it.
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              setFailed(false)
              retry?.()
              ref.current?.load()
            }}
          >
            Retry
          </Button>
        </div>
      )}
    </div>
  )
}

import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { PauseSmIcon, PlaySmIcon } from '@/components/ui/icons'
import { Slider } from '@/components/ui/slider'
import { fileNameOf } from '@/lib/path-names'

/** The address a workspace recording plays from. Absent: links stay links. */
export const ChatAudioContext = createContext<((path: string) => string) | undefined>(undefined)

/** One recording plays at a time, across every open conversation. */
let playing: HTMLAudioElement | undefined

function clock(seconds: number) {
  const whole = Math.floor(seconds)
  const hours = Math.floor(whole / 3600)
  const minutes = Math.floor(whole / 60) % 60
  const rest = String(whole % 60).padStart(2, '0')
  return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`
}

/** A linked recording, played in the reply. Nothing is read before the first Play. */
export function ChatAudio({ path, children }: { path: string; children: ReactNode }) {
  const src = useContext(ChatAudioContext)?.(path)
  return (
    <AudioPlayer key={src} src={src} name={fileNameOf(path)}>
      {children}
    </AudioPlayer>
  )
}

function AudioPlayer({ src, name, children }: { src?: string; name: string; children: ReactNode }) {
  const audio = useRef<HTMLAudioElement>(null)
  const [active, setActive] = useState(false)
  const [failed, setFailed] = useState(false)
  const [time, setTime] = useState(0)
  const [length, setLength] = useState<number>()
  /** Where the thumb is held. The recording moves there once it is released. */
  const [held, setHeld] = useState<number>()
  const position = held ?? time

  useEffect(() => {
    const element = audio.current
    return () => {
      element?.pause()
      if (playing === element) playing = undefined
    }
  }, [])

  function toggle() {
    const element = audio.current!
    if (active) return element.pause()
    if (failed) {
      setFailed(false)
      element.load()
    }
    if (playing !== element) playing?.pause()
    playing = element
    // A failure arrives as the element's error event; a pause before the start is not one.
    element.play().catch(() => {})
  }

  return (
    <div
      role="group"
      aria-label={name}
      data-slot="chat-audio"
      className="surface-inset my-3 flex h-control-lg items-center gap-2 pr-3 pl-1 text-xs text-chat-foreground-faint first:mt-0 last:mb-0"
    >
      <audio
        ref={audio}
        src={src}
        preload="none"
        onPlay={() => setActive(true)}
        onPause={() => setActive(false)}
        onTimeUpdate={(event) => setTime(event.currentTarget.currentTime)}
        onDurationChange={({ currentTarget: { duration } }) =>
          setLength(Number.isFinite(duration) && duration > 0 ? duration : undefined)
        }
        onError={() => {
          setActive(false)
          setFailed(true)
        }}
      />
      <IconButton size="sm" label={`${active ? 'Pause' : 'Play'} ${name}`} onClick={toggle}>
        {active ? <PauseSmIcon /> : <PlaySmIcon />}
      </IconButton>
      <span className="max-w-1/2 shrink-0 truncate font-medium">{children}</span>
      <Slider
        className="min-w-0 flex-1"
        trackClassName="bg-accent"
        disabled={length === undefined}
        max={length ?? 1}
        step={length === undefined ? 1 : Math.min(1, length / 100)}
        value={[position]}
        thumbProps={{ 'aria-label': `Position in ${name}`, 'aria-valuetext': clock(position) }}
        onValueChange={([next]) => setHeld(next)}
        onValueCommit={([next]) => {
          setHeld(undefined)
          if (next === undefined) return
          setTime(next)
          audio.current!.currentTime = next
        }}
      />
      <span role={failed ? 'status' : undefined} className="shrink-0 tabular-nums">
        {failed
          ? 'Could not play this file'
          : length === undefined
            ? clock(position)
            : `${clock(position)} / ${clock(length)}`}
      </span>
    </div>
  )
}

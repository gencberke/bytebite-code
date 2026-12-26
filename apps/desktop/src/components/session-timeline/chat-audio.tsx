import { createContext, useContext, useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { PauseSmIcon, PlaySmIcon, SoundOffIcon, SoundOnIcon } from '@/components/ui/icons'
import { Slider } from '@/components/ui/slider'
import { fileNameOf } from '@/lib/path-names'
import { OpenFileContext } from './file-reference'

/** The address a workspace recording plays from. Absent: links stay links. */
export const ChatAudioContext = createContext<((path: string) => string) | undefined>(undefined)

/** One recording plays at a time, across every open conversation. */
let playing: HTMLMediaElement | undefined

export function claimPlayback(element: HTMLMediaElement) {
  if (playing !== element) playing?.pause()
  playing = element
}

export function releasePlayback(element: HTMLMediaElement) {
  element.pause()
  if (playing === element) playing = undefined
}

const volumeKey = 'bytebite-code.audio-volume'

/** Every player shares one volume from 0 to 1, kept for the next start. */
let volume = savedVolume()
/** What the speaker button returns to after muting. */
let audible = volume || 1
const listeners = new Set<() => void>()

function savedVolume() {
  try {
    const saved = Number(localStorage.getItem(volumeKey) ?? 1)
    return saved >= 0 && saved <= 1 ? saved : 1
  } catch {
    return 1
  }
}

function changeVolume(next: number) {
  volume = next
  if (next) audible = next
  for (const notify of listeners) notify()
  try {
    localStorage.setItem(volumeKey, String(next))
  } catch {
    // Without storage only the volume at the next start is lost.
  }
}

function useVolume() {
  return useSyncExternalStore(
    (notify) => {
      listeners.add(notify)
      return () => listeners.delete(notify)
    },
    () => volume
  )
}

function clock(seconds: number) {
  const whole = Math.floor(seconds)
  const hours = Math.floor(whole / 3600)
  const minutes = Math.floor(whole / 60) % 60
  const rest = String(whole % 60).padStart(2, '0')
  return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`
}

/** The bar stays plain until the pointer or the keyboard reaches the player. */
const thumb = 'size-3 can-hover:opacity-0 can-hover:group-hover/audio:opacity-100 focus-visible:opacity-100'

/** A linked recording, played in the reply. Nothing is read before the first Play. */
export function ChatAudio({ path, children }: { path: string; children: ReactNode }) {
  const src = useContext(ChatAudioContext)?.(path)
  return (
    <AudioPlayer key={src} src={src} path={path}>
      {children}
    </AudioPlayer>
  )
}

function AudioPlayer({ src, path, children }: { src?: string; path: string; children: ReactNode }) {
  const name = fileNameOf(path)
  const audio = useRef<HTMLAudioElement>(null)
  const [active, setActive] = useState(false)
  const [failed, setFailed] = useState(false)
  const [time, setTime] = useState(0)
  const [length, setLength] = useState<number>()
  /** Where the thumb is held. The recording moves there once it is released. */
  const [held, setHeld] = useState<number>()
  const keyboard = useRef(false)
  const seeking = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const position = held ?? time
  const level = useVolume()

  useEffect(() => {
    const element = audio.current
    return () => {
      clearTimeout(seeking.current)
      seeking.current = undefined
      if (element) releasePlayback(element)
    }
  }, [])

  useEffect(() => {
    audio.current!.volume = level
  }, [level])

  function seek(next: number) {
    setHeld(undefined)
    setTime(next)
    audio.current!.currentTime = next
  }

  // A keyboard step commits immediately in Radix. Keep the first step responsive,
  // then move the thumb without reading an overlapping range for every repeat.
  function changePosition([next]: number[]) {
    if (next === undefined) return
    if (!keyboard.current) return setHeld(next)
    const repeat = seeking.current !== undefined
    clearTimeout(seeking.current)
    if (repeat) setHeld(next)
    else seek(next)
    seeking.current = setTimeout(() => {
      seeking.current = undefined
      if (repeat && audio.current) seek(next)
    }, 150)
  }

  function toggle() {
    const element = audio.current!
    if (active) return element.pause()
    const atEnd = element.ended && (!Number.isFinite(element.duration) || element.currentTime >= element.duration)
    if (failed || atEnd) {
      if (failed) setFailed(false)
      element.load()
    }
    claimPlayback(element)
    // A failure arrives as the element's error event; a pause before the start is not one.
    element.play().catch(() => {})
  }

  return (
    <div
      role="group"
      aria-label={name}
      data-slot="chat-audio"
      className="relative my-3 w-80 max-w-full text-xs first:mt-0 last:mb-0"
    >
      {/* Find and screen readers reach the author's words, so the file name is only drawn. */}
      <div aria-hidden title={path} className="mb-1 truncate text-chat-foreground-faint">
        {name}
      </div>
      <span className="sr-only">
        <OpenFileContext.Provider value={undefined}>{children}</OpenFileContext.Provider>
      </span>
      <div className="group/audio surface-inset flex h-control-lg items-center gap-2 rounded-full px-1 text-chat-foreground">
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
            clearTimeout(seeking.current)
            seeking.current = undefined
            setActive(false)
            setFailed(true)
            setLength(undefined)
            setTime(0)
            setHeld(undefined)
          }}
        />
        <IconButton
          size="sm"
          className="rounded-full"
          label={`${active ? 'Pause' : 'Play'} ${name}`}
          tooltip={active ? 'Pause' : 'Play'}
          onClick={toggle}
        >
          {active ? <PauseSmIcon /> : <PlaySmIcon />}
        </IconButton>
        <span
          role={failed ? 'status' : undefined}
          className={failed ? 'min-w-0 flex-1 truncate' : 'shrink-0 tabular-nums'}
        >
          {failed
            ? 'Could not play this file'
            : length === undefined
              ? clock(position)
              : `${clock(position)} / ${clock(length)}`}
        </span>
        {!failed && (
          <Slider
            className="min-w-0 flex-1"
            // Dimmed until the length is known, so it starts from a stronger track.
            trackClassName={length === undefined ? 'bg-accent-pressed' : 'bg-accent'}
            disabled={length === undefined}
            max={length ?? 1}
            step={length === undefined ? 1 : Math.min(1, length / 100)}
            value={[position]}
            thumbProps={{
              className: length === undefined ? 'opacity-0' : thumb,
              'aria-label': `Position in ${name}`,
              'aria-valuetext': clock(position)
            }}
            onKeyDownCapture={() => {
              keyboard.current = true
            }}
            onPointerDownCapture={() => {
              keyboard.current = false
              clearTimeout(seeking.current)
              seeking.current = undefined
            }}
            onValueChange={changePosition}
            onValueCommit={([next]) => {
              if (!keyboard.current && next !== undefined) seek(next)
            }}
          />
        )}
        {/* The slider opens away from the speaker, so the button stays under the pointer. */}
        <div className="group/volume flex shrink-0 items-center">
          <div className="w-20 overflow-hidden transition-reveal can-hover:w-0 can-hover:opacity-0 can-hover:group-hover/volume:w-20 can-hover:group-hover/volume:opacity-100 can-hover:group-has-[:focus-visible]/volume:w-20 can-hover:group-has-[:focus-visible]/volume:opacity-100">
            <Slider
              className="mx-2 h-control-sm w-16"
              trackClassName="bg-accent"
              max={1}
              step={0.05}
              value={[level]}
              thumbProps={{
                className: 'size-3',
                'aria-label': 'Volume',
                'aria-valuetext': `${Math.round(level * 100)}%`
              }}
              onValueChange={([next]) => next !== undefined && changeVolume(next)}
            />
          </div>
          <IconButton
            size="sm"
            className="rounded-full"
            label={level ? 'Mute' : 'Unmute'}
            onClick={() => changeVolume(level ? 0 : audible)}
          >
            {level ? <SoundOnIcon /> : <SoundOffIcon />}
          </IconButton>
        </div>
      </div>
    </div>
  )
}

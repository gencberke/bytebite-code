import { createContext, useContext, useEffect, useRef, useState } from 'react'
import { motionReduced } from '@/lib/motion-preference'

// The reveal advances at most once per step: every reveal re-renders and re-parses the streaming
// block and starts one fade, so stepping on every frame cost a third of the CPU while streaming
// (GEN-193). About twenty steps a second (every third frame at 60 Hz) still read as a steady flow.
const STEP_MS = 48
// Each step reveals this share of the backlog, so a burst drains about as fast as it did when the
// reveal stepped on every frame.
const CATCH_UP_STEPS = 3
// A short arrival fits in one reveal. Splitting it over several frames repeatedly
// parses and lays out the same line while waiting for the next provider update.
const SHORT_ARRIVAL = 32

/** A modal covers this transcript while the engine continues ingesting its reply. */
export const ReplyCoveredContext = createContext(false)

function endOfWord(text: string, index: number): number {
  const next = text.slice(index).search(/\s/)
  return next === -1 ? text.length : index + next
}

/**
 * Reveals streamed text at a steady pace instead of in the bursts it arrives in, in steps of
 * at least `STEP_MS`.
 * Settled text, text that is not an extension of what is shown, reduced motion and a
 * hidden window (which draws no frames to pace over) all show the full text at once.
 */
export function usePacedText(text: string, streaming: boolean) {
  const covered = useContext(ReplyCoveredContext)
  const wasCovered = useRef(false)
  const checkpoint = useRef<string>(undefined)
  const caughtUp = useRef<string | undefined>(undefined)
  const [shown, setShown] = useState(streaming ? 0 : text.length)
  const shownRef = useRef(shown)
  const previousText = useRef(text)
  const lastStep = useRef<number | undefined>(undefined)

  useEffect(() => {
    if (covered) {
      wasCovered.current = true
      return
    }
    const resume = wasCovered.current
    wasCovered.current = false
    if (resume) caughtUp.current = text
    else if (caughtUp.current !== text) caughtUp.current = undefined
    const extendsPrevious = text.startsWith(previousText.current.slice(0, shownRef.current))
    previousText.current = text
    if (!streaming || resume || !extendsPrevious || motionReduced() || document.hidden) {
      shownRef.current = text.length
      setShown(text.length)
      return
    }
    let frame = 0
    const step = (time: number) => {
      const backlog = text.length - shownRef.current
      if (backlog <= 0) return
      if (lastStep.current === undefined || time - lastStep.current >= STEP_MS) {
        lastStep.current = time
        const target = shownRef.current + Math.max(SHORT_ARRIVAL, Math.ceil(backlog / CATCH_UP_STEPS))
        shownRef.current = Math.min(text.length, endOfWord(text, target))
        setShown(shownRef.current)
      }
      if (shownRef.current < text.length) frame = requestAnimationFrame(step)
    }
    if (shownRef.current < text.length) frame = requestAnimationFrame(step)
    return () => cancelAnimationFrame(frame)
  }, [text, streaming, covered])

  if (covered) {
    // Bounded checkpoints prepare Markdown without drawing or waking React for each fragment.
    if (streaming && text.length <= 64 * 1024 && Math.abs(text.length - (checkpoint.current?.length ?? shown)) >= 384)
      checkpoint.current = text
    return {
      text: previousText.current.slice(0, shown),
      fadeWords: streaming && shown > 0,
      coveredSource: checkpoint.current
    }
  }
  checkpoint.current = undefined
  // Text received behind a modal is already history. Paint it in one pass on return;
  // only later, newly visible arrivals should start word animations.
  if (wasCovered.current || caughtUp.current === text) return { text, fadeWords: false }
  const noMotion = motionReduced() || document.hidden
  return { text: streaming ? text.slice(0, shown) : text, fadeWords: streaming && !noMotion }
}

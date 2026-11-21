import { useEffect, useRef, useState } from 'react'
import { motionReduced } from '@/lib/motion-preference'

// The reveal advances at most once per step: every reveal re-renders and re-parses the streaming
// block and starts one fade, so stepping on every frame cost a third of the CPU while streaming
// (GEN-193). About twenty steps a second (every third frame at 60 Hz) still read as a steady flow.
const STEP_MS = 48
// Each step reveals this share of the backlog, so a burst drains about as fast as it did when the
// reveal stepped on every frame.
const CATCH_UP_STEPS = 3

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
export function usePacedText(text: string, streaming: boolean): string {
  const [shown, setShown] = useState(streaming ? 0 : text.length)
  const shownRef = useRef(shown)
  const previousText = useRef(text)
  const lastStep = useRef<number | undefined>(undefined)

  useEffect(() => {
    const extendsPrevious = text.startsWith(previousText.current.slice(0, shownRef.current))
    previousText.current = text
    if (!streaming || !extendsPrevious || motionReduced() || document.hidden) {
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
        const target = shownRef.current + Math.max(2, Math.ceil(backlog / CATCH_UP_STEPS))
        shownRef.current = Math.min(text.length, endOfWord(text, target))
        setShown(shownRef.current)
      }
      frame = requestAnimationFrame(step)
    }
    frame = requestAnimationFrame(step)
    return () => cancelAnimationFrame(frame)
  }, [text, streaming])

  return streaming ? text.slice(0, shown) : text
}

import { useEffect, useRef, useState } from 'react'
import { motionReduced } from '@/lib/motion-preference'

// A backlog is revealed over about this many frames, so bursts read as a steady flow.
const CATCH_UP_FRAMES = 12

function endOfWord(text: string, index: number): number {
  const next = text.slice(index).search(/\s/)
  return next === -1 ? text.length : index + next
}

/**
 * Reveals streamed text at a steady pace instead of in the bursts it arrives in.
 * Settled text, text that is not an extension of what is shown, reduced motion and a
 * hidden window (which draws no frames to pace over) all show the full text at once.
 */
export function usePacedText(text: string, streaming: boolean): string {
  const [shown, setShown] = useState(streaming ? 0 : text.length)
  const shownRef = useRef(shown)
  const previousText = useRef(text)

  useEffect(() => {
    const extendsPrevious = text.startsWith(previousText.current.slice(0, shownRef.current))
    previousText.current = text
    if (!streaming || !extendsPrevious || motionReduced() || document.hidden) {
      shownRef.current = text.length
      setShown(text.length)
      return
    }
    let frame = 0
    const step = () => {
      const backlog = text.length - shownRef.current
      if (backlog <= 0) return
      const target = shownRef.current + Math.max(2, Math.ceil(backlog / CATCH_UP_FRAMES))
      shownRef.current = Math.min(text.length, endOfWord(text, target))
      setShown(shownRef.current)
      frame = requestAnimationFrame(step)
    }
    frame = requestAnimationFrame(step)
    return () => cancelAnimationFrame(frame)
  }, [text, streaming])

  return text.slice(0, shown)
}

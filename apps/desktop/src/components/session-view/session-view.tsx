import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { motionReduced } from '@/lib/motion-preference'
import { JumpToLatest } from './jump-to-latest'

/** How far from the end the reader may scroll and still count as following the latest. */
const FOLLOW_THRESHOLD = 48

type SessionViewProps = {
  /** The timeline: turns and their Items. */
  timeline: ReactNode
  /** Cards docked above the composer: a pending Request, queued messages. */
  dock?: ReactNode
  composer: ReactNode
}

/**
 * The open session: a scrolling timeline and, below it, the dock and the composer, all in
 * one column. While the reader is at the end, new content keeps the view at the end;
 * once they scroll away, a pill offers the way back.
 */
export function SessionView({ timeline, dock, composer }: SessionViewProps) {
  const scroller = useRef<HTMLDivElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const following = useRef(true)
  const [awayFromEnd, setAwayFromEnd] = useState(false)

  const scrollToEnd = useCallback((smooth: boolean) => {
    const element = scroller.current
    if (!element) return
    element.scrollTo({ top: element.scrollHeight, behavior: smooth && !motionReduced() ? 'smooth' : 'auto' })
  }, [])

  useLayoutEffect(() => scrollToEnd(false), [scrollToEnd])

  useEffect(() => {
    const element = content.current
    if (!element) return
    const observer = new ResizeObserver(() => {
      if (following.current) scrollToEnd(false)
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [scrollToEnd])

  const onScroll = () => {
    const element = scroller.current
    if (!element) return
    const distance = element.scrollHeight - element.scrollTop - element.clientHeight
    following.current = distance <= FOLLOW_THRESHOLD
    setAwayFromEnd(!following.current)
  }

  return (
    <div data-slot="session-view" className="relative flex min-h-0 flex-1 flex-col text-chat-foreground">
      <div ref={scroller} onScroll={onScroll} className="min-h-0 flex-1 overflow-y-auto px-3 pt-10 pb-10 [scrollbar-gutter:stable]">
        <div ref={content} className="mx-auto flex w-full max-w-(--chat-content-max-width) flex-col gap-5">
          {timeline}
        </div>
      </div>
      <div className="relative shrink-0 px-3 pb-3">
        {awayFromEnd ? (
          <div className="absolute inset-x-0 -top-12 flex justify-center">
            <JumpToLatest onJump={() => scrollToEnd(true)} />
          </div>
        ) : null}
        <div className="mx-auto flex w-full max-w-(--chat-content-max-width) flex-col gap-2">
          {dock}
          {composer}
        </div>
      </div>
    </div>
  )
}

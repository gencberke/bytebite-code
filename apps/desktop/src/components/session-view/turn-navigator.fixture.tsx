import { useRef, useState } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import { UserMessage } from '@/components/session-timeline/user-message'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { SessionView } from './session-view'
import { turns } from './turn-navigator-samples'

// Pending GEN-327. Only this gallery Session has a Turn navigator.
const widths = ['scale-x-100', 'scale-x-75', 'scale-x-50', 'scale-x-35']
const timeline = turns.map(({ prompt: question, reply, duration, detail, progress }, index) => (
  <div key={question} data-turn-index={index}>
    <SessionTurn
      user={<UserMessage message={{ ...prompt, text: question, timeLabel: `2:0${index} PM` }} />}
      bar={{ ...bars.completed, durationLabel: duration }}
      work={<AssistantMessage message={{ text: progress, timeLabel: `2:0${index} PM` }} />}
      answer={
        <AssistantMessage
          message={{ text: detail ? reply + '\n\n' + detail : reply, timeLabel: `2:0${index} PM` }}
          showControls
        />
      }
    />
  </div>
))

function TurnNavigatorDemo() {
  const frame = useRef<HTMLDivElement>(null)
  const [current, setCurrent] = useState(turns.length - 1)
  const [preview, setPreview] = useState<number>()

  function track(scroll: HTMLElement) {
    if (scroll.dataset.slot !== 'history-scroll') return
    const line = scroll.getBoundingClientRect().top + scroll.clientHeight / 4
    const atEnd = scroll.scrollHeight - scroll.scrollTop <= scroll.clientHeight + 1
    const rows = Array.from(scroll.querySelectorAll<HTMLElement>('[data-turn-index]'))
    setCurrent(
      atEnd
        ? turns.length - 1
        : Math.max(
            0,
            rows.findLastIndex((row) => row.getBoundingClientRect().top <= line)
          )
    )
  }

  function jump(index: number) {
    const scroll = frame.current?.querySelector<HTMLElement>('[data-slot="history-scroll"]')
    const row = scroll?.querySelector<HTMLElement>(`[data-turn-index="${index}"]`)
    if (!scroll || !row) return
    const first = scroll.querySelector<HTMLElement>('[data-turn-index]')
    if (first) scroll.scrollTop = row.getBoundingClientRect().top - first.getBoundingClientRect().top
  }

  return (
    <div
      ref={frame}
      onScrollCapture={(event) => track(event.target as HTMLElement)}
      className="relative flex h-170 w-240 max-w-screen flex-col max-[54rem]:pl-12 bg-chat-canvas"
    >
      <div
        role="group"
        aria-label="Conversation turns"
        className="absolute left-2 top-1/2 z-10 flex -translate-y-1/2 flex-col"
      >
        {turns.map(({ prompt, reply }, index) => {
          const active = current === index
          const distance = Math.abs(index - (preview ?? current))
          return (
            <Tooltip
              key={prompt}
              delayDuration={80}
              open={preview === index}
              onOpenChange={(open) => setPreview((old) => (open ? index : old === index ? undefined : old))}
            >
              <TooltipTrigger asChild>
                <Button
                  variant="ghost"
                  size="2xs"
                  className="h-2.5 w-11 justify-start hover:bg-transparent"
                  aria-label={`Turn ${index + 1}: ${prompt}`}
                  aria-current={active ? 'location' : undefined}
                  onClick={() => jump(index)}
                >
                  <span
                    className={cn(
                      'h-0.5 w-7 origin-left rounded-full motion-safe:transition-transform',
                      widths[distance] ?? 'scale-x-25',
                      preview === index || (active && preview === undefined)
                        ? 'bg-foreground'
                        : active
                          ? 'bg-foreground/50'
                          : 'bg-foreground/25'
                    )}
                  />
                </Button>
              </TooltipTrigger>
              <TooltipContent
                side="right"
                sideOffset={4}
                className="w-80 rounded-lg bg-popover p-3 text-row text-wrap text-popover-foreground"
              >
                <p className="line-clamp-2 font-medium">{prompt}</p>
                <p className="mt-1 line-clamp-3 text-muted-foreground">{reply}</p>
              </TooltipContent>
            </Tooltip>
          )
        })}
      </div>
      <SessionView timeline={timeline} composer={<ComposerDemo codex />} />
    </div>
  )
}

export const interactive = defineFixture({ render: () => <TurnNavigatorDemo /> })

import { useRef, useState } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import { UserMessage } from '@/components/session-timeline/user-message'
import { defineFixture } from '@/fixtures/define-fixture'
import { TurnNavigator } from './turn-navigator'
import { SessionView } from './session-view'
import { turns } from './turn-navigator-samples'

const entries = turns.map(({ prompt, reply }, position) => ({ id: String(position), position, prompt, reply }))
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
      <TurnNavigator current={current} view={{ entries, last: entries.length - 1, jump }} />
      <SessionView timeline={timeline} composer={<ComposerDemo codex />} />
    </div>
  )
}

export const interactive = defineFixture({ render: () => <TurnNavigatorDemo /> })

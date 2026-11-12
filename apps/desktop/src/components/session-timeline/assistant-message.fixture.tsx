import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { richAnswer } from './timeline-samples'

// Simulates a provider sending a reply in uneven chunks, so pacing and the word fade can be watched.
function StreamingReplay() {
  const [run, setRun] = useState(0)
  const [received, setReceived] = useState(0)
  const words = richAnswer.text.split(/(?<=\s)/)

  useEffect(() => {
    setReceived(0)
    let count = 0
    const timer = window.setInterval(() => {
      count = Math.min(words.length, count + 3 + Math.floor(Math.random() * 10))
      setReceived(count)
      if (count >= words.length) window.clearInterval(timer)
    }, 220)
    return () => window.clearInterval(timer)
  }, [run, words.length])

  const streaming = received < words.length
  return (
    <div className="flex flex-col gap-3">
      <Button variant="outline" size="xs" className="self-start" onClick={() => setRun((value) => value + 1)}>
        Replay
      </Button>
      <AssistantMessage
        key={run}
        message={{ ...richAnswer, text: words.slice(0, received).join('') }}
        streaming={streaming}
        showControls
      />
    </div>
  )
}

export const streamingReply = defineFixture({
  render: () => (
    <ChatFrame>
      <StreamingReplay />
    </ChatFrame>
  )
})

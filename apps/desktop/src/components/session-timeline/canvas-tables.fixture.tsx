// Pending GEN-250 (not approved): tables on the canvas instead of in a well, after the owner
// adopted fullness proposal 3. Each state shows today's approved table and the proposal.
import type { ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { canvasTableReading } from './canvas-table-reading'
import { tableAnswers } from './pending-turn-samples'
import type { AssistantMessageView } from './timeline-view'

function Pair({ message }: { message: AssistantMessageView }) {
  return (
    <>
      <Labeled name="Now: in a well">
        <AssistantMessage message={message} />
      </Labeled>
      <Labeled name="Proposal: on the canvas">
        <div className={canvasTableReading}>
          <AssistantMessage message={message} />
        </div>
      </Labeled>
    </>
  )
}

function Labeled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      {children}
    </div>
  )
}

export const table = defineFixture({
  render: () => (
    <ChatFrame>
      <Pair message={tableAnswers.plain} />
    </ChatFrame>
  )
})

/** Wider than the column: it scrolls sideways inside the reply; the column does not grow. */
export const wideTable = defineFixture({
  render: () => (
    <ChatFrame>
      <Pair message={tableAnswers.wide} />
    </ChatFrame>
  )
})

export const tableInList = defineFixture({
  render: () => (
    <ChatFrame>
      <Pair message={tableAnswers.inList} />
    </ChatFrame>
  )
})

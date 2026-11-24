import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { useState } from 'react'
import { OpenFileContext, fileReferenceLabel, type FileReference } from './file-reference'
import { answer, fileLinksAnswer, richAnswer, tableAnswers } from './timeline-samples'

export const proseCodeAndTable = defineFixture({
  render: () => (
    <ChatFrame>
      <AssistantMessage message={richAnswer} showControls />
    </ChatFrame>
  )
})

/** A table on the canvas: a rule under the header and between rows, numbers in their columns. */
export const table = defineFixture({
  render: () => (
    <ChatFrame>
      <AssistantMessage message={tableAnswers.plain} />
    </ChatFrame>
  )
})

/** Wider than the column: it scrolls sideways inside the reply, the cut edge fades, the column does not grow. */
export const wideTable = defineFixture({
  render: () => (
    <ChatFrame>
      <AssistantMessage message={tableAnswers.wide} />
    </ChatFrame>
  )
})

export const tableInList = defineFixture({
  render: () => (
    <ChatFrame>
      <AssistantMessage message={tableAnswers.inList} />
    </ChatFrame>
  )
})

export const inlineCodeAndLinks = defineFixture({
  render: () => (
    <ChatFrame>
      <AssistantMessage message={answer} />
    </ChatFrame>
  )
})

function FileLinksDemo() {
  const [opened, setOpened] = useState<FileReference>()
  return (
    <OpenFileContext.Provider value={{ destination: 'editor', open: setOpened }}>
      <ChatFrame>
        <AssistantMessage message={fileLinksAnswer} />
        <p className="text-xs text-muted-foreground">Opened: {opened ? fileReferenceLabel(opened) : 'nothing yet'}</p>
      </ChatFrame>
    </OpenFileContext.Provider>
  )
}

export const fileLinks = defineFixture({ render: () => <FileLinksDemo /> })

import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { useState } from 'react'
import { OpenFileContext, fileReferenceLabel, type FileReference } from './file-reference'
import { answer, fileLinksAnswer, richAnswer } from './timeline-samples'

export const proseCodeAndTable = defineFixture({
  render: () => (
    <ChatFrame>
      <AssistantMessage message={richAnswer} showControls />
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
    <OpenFileContext.Provider value={setOpened}>
      <ChatFrame>
        <AssistantMessage message={fileLinksAnswer} />
        <p className="text-2xs text-muted-foreground">Opened: {opened ? fileReferenceLabel(opened) : 'nothing yet'}</p>
      </ChatFrame>
    </OpenFileContext.Provider>
  )
}

export const fileLinks = defineFixture({ render: () => <FileLinksDemo /> })

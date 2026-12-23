import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { useState, type ReactNode } from 'react'
import { OpenPageContext, type OpenedPage } from './chat-page'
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

// Compare new reply states at the full desktop conversation width.
function ReplyFrame({ children }: { children: ReactNode }) {
  return <div className="w-(--chat-content-max-width) bg-chat-canvas py-6 text-chat-foreground">{children}</div>
}

/** Proposed visual reply for GEN-357. The numbers describe a deliberately simple example. */
export const visualReply = defineFixture({
  render: () => (
    <ReplyFrame>
      <AssistantMessage
        message={{
          timeLabel: '',
          text: [
            'At **18 requests/s**, five connections cannot keep up. Try increasing the pool to eight.',
            '',
            '```visual',
            // ui-check-ignore raw-input: sample source in a visual fence, rendered by Slider
            '<label>Connections<input type="range" name="pool" min="1" max="12" value="5"></label>',
            '<section data-tab="Capacity"><p>Requests served per second</p><meter aria-label="Requests served per second" max="30" data-expr="pool / 0.4"></meter><p>Queue growth: <output data-expr="max(0, 18 - pool / 0.4)"></output> requests/s</p></section>',
            '<section data-tab="Assumptions"><p>Each request holds one connection for 400 ms.</p></section>',
            '<details><summary>Why eight?</summary><p>Seven can serve 17.5 requests/s. Eight can serve 20.</p></details>',
            '```',
            '',
            '```mermaid',
            'flowchart LR',
            'A[Requests] --> B[Queue] --> C[Pool] --> D[Database]',
            '```'
          ].join('\n')
        }}
      />
    </ReplyFrame>
  )
})

export const technicalReply = defineFixture({
  render: () => (
    <ReplyFrame>
      <AssistantMessage
        message={{
          timeLabel: '',
          text: [
            'The maximum throughput depends on the connection count and query duration.',
            '',
            '```math',
            'R = \\frac{n}{t}',
            '```',
            '',
            '```ts',
            'const capacity = (connections: number) => connections / 0.4',
            '```',
            '',
            '| Connections | Requests/s |',
            '| ---: | ---: |',
            '| 5 | 12.5 |',
            '| 8 | 20 |',
            '| 12 | 30 |'
          ].join('\n')
        }}
      />
    </ReplyFrame>
  )
})

/** Proposed card for an HTML page the agent links (GEN-363): live in the reply, and one that is too large. */
export const linkedPage = defineFixture({
  render: () => (
    <OpenFileContext.Provider value={{ destination: 'side-panel', open: () => {} }}>
      <OpenPageContext.Provider
        value={async (path): Promise<OpenedPage> =>
          path.includes('full') ? { kind: 'tooLarge' } : { kind: 'ready', url: 'about:blank' }
        }
      >
        <ReplyFrame>
          <AssistantMessage
            message={{
              timeLabel: '',
              text: [
                'I compared three Dashboard layouts with the same sample data.',
                '',
                '[Dashboard layouts](artifacts/dashboard-variants/dashboard.html)',
                '',
                'Layout C keeps the recap and the conversation side by side.',
                '',
                '[**Every state in one page**](artifacts/dashboard-variants/full.html)'
              ].join('\n')
            }}
          />
        </ReplyFrame>
      </OpenPageContext.Provider>
    </OpenFileContext.Provider>
  )
})

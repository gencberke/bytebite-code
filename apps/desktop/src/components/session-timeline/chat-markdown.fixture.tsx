import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { ChatAudioContext } from './chat-audio'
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

/** Twelve seconds of a quiet tone: 8 kHz, 8-bit mono WAV. */
function sampleTone() {
  const rate = 8000
  const samples = rate * 12
  const wav = new DataView(new ArrayBuffer(44 + samples))
  const text = (at: number, value: string) => [...value].forEach((c, i) => wav.setUint8(at + i, c.charCodeAt(0)))
  text(0, 'RIFF')
  wav.setUint32(4, 36 + samples, true)
  text(8, 'WAVEfmt ')
  wav.setUint32(16, 16, true)
  wav.setUint16(20, 1, true)
  wav.setUint16(22, 1, true)
  wav.setUint32(24, rate, true)
  wav.setUint32(28, rate, true)
  wav.setUint16(32, 1, true)
  wav.setUint16(34, 8, true)
  text(36, 'data')
  wav.setUint32(40, samples, true)
  for (let i = 0; i < samples; i++) wav.setUint8(44 + i, 128 + 12 * Math.sin((i * 2 * Math.PI * 330) / rate))
  return new Blob([wav.buffer], { type: 'audio/wav' })
}

function LinkedAudio() {
  const tone = useMemo(sampleTone, [])
  const [sampleRecording, setSampleRecording] = useState<string>()
  useEffect(() => {
    const url = URL.createObjectURL(tone)
    setSampleRecording(url)
    return () => URL.revokeObjectURL(url)
  }, [tone])
  if (!sampleRecording) return null
  return (
    <OpenFileContext.Provider value={{ destination: 'side-panel', open: () => {} }}>
      <ChatAudioContext.Provider value={() => sampleRecording}>
        <ReplyFrame>
          <AssistantMessage
            message={{
              timeLabel: '',
              text: [
                'I exported both takes from the same script.',
                '',
                '[intro-take-1.mp3](artifacts/intro-take-1.mp3)',
                '',
                'The second take leaves a longer pause after the title.',
                '',
                '[intro-take-2-with-a-longer-pause-after-the-title.wav](artifacts/intro-take-2.wav)'
              ].join('\n')
            }}
          />
        </ReplyFrame>
      </ChatAudioContext.Provider>
    </OpenFileContext.Provider>
  )
}

/** Proposed player for a recording the agent links. Its length is known once it plays. */
export const linkedAudio = defineFixture({ render: () => <LinkedAudio /> })

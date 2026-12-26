// Files a Turn made, as cards below its reply.
import type { ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { OpenFileContext } from './file-reference'
import { SessionTurn } from './session-turn'
import { bars } from './timeline-samples'
import { TurnChangesLine } from './turn-changes-line'
import { TurnFiles, type TurnFileView } from './turn-files'
import { UserMessage } from './user-message'

const noop = () => undefined

const deck: TurnFileView = { path: 'out/launch-plan.pptx', detail: 'PowerPoint · 2.4 MB' }
const several: TurnFileView[] = [
  deck,
  { path: 'out/launch-plan.pdf', detail: 'PDF · 860 KB' },
  { path: 'out/demo-walkthrough.mp4', detail: 'Video · 18 MB' }
]
const many: TurnFileView[] = [
  ...several,
  { path: 'out/budget-by-quarter-and-region-final.xlsx', detail: 'Excel · 96 KB' },
  { path: 'out/cover.png', detail: 'Image · 410 KB' },
  { path: 'out/voiceover.mp3', detail: 'Audio · 3.1 MB' }
]

function Reply({ prompt, text, files, code }: { prompt: string; text: string; files: TurnFileView[]; code?: boolean }) {
  return (
    <SessionTurn
      user={<UserMessage message={{ text: prompt, timeLabel: '1:52 PM', delivery: 'sent' }} />}
      bar={bars.completed}
      work={null}
      answer={<AssistantMessage message={{ text, timeLabel: '1:53 PM' }} />}
      changes={
        <>
          <TurnFiles files={files} />
          {code ? (
            <TurnChangesLine changes={{ fileCount: 3, additions: 41, deletions: 7, kind: 'edited' }} onOpen={noop} />
          ) : null}
        </>
      }
    />
  )
}

const frame = (children: ReactNode) =>
  defineFixture({
    render: () => (
      <OpenFileContext.Provider value={{ destination: 'side-panel', open: noop }}>
        <ChatFrame>{children}</ChatFrame>
      </OpenFileContext.Provider>
    )
  })

export const oneFile = frame(
  <Reply
    prompt="Turn the launch notes into a deck."
    text="The deck is ready. It opens with the timeline."
    files={[deck]}
  />
)

/** Files to look at stand above the code changes, which keep their own line. */
export const filesAndCode = frame(
  <Reply
    prompt="Make the deck, a PDF copy and a short demo video."
    text="All three are ready. I also updated the export script."
    files={several}
    code
  />
)

export const manyFiles = frame(
  <Reply prompt="Build the whole launch kit." text="The launch kit is ready." files={many} />
)

export const narrow = frame(
  <div className="w-72">
    <TurnFiles files={several} />
  </div>
)

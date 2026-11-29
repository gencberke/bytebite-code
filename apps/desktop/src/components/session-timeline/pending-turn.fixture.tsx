// GEN-250 drawings for Turn changes and the remaining tool rows and wording.
import { useState, type ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { ChatImagePreview, ChatImageThumbnail } from './chat-image'
import { EmptyReasoningLine, FileWriteLine } from './pending-tool-lines'
import {
  calmRuns,
  changes,
  chartImage,
  commandLines,
  fileWrites,
  imageAnswer,
  lines,
  speedAnswer,
  speedPrompt
} from './pending-turn-samples'
import type { TurnChangesSummaryView } from './pending-turn-view'
import { calmToolRunSummary, commandTitle } from './pending-turn-wording'
import { ReasoningRow } from './reasoning-row'
import { SessionTurn } from './session-turn'
import { reasoning } from './timeline-samples'
import type { ToolRunView } from './timeline-view'
import { toolRunSummary } from './tool-call-wording'
import { ToolLine } from './tool-line'
import { ToolRun } from './tool-run'
import { TurnChangesLine, type TurnChangesLineView } from './turn-changes-line'
import { UserMessage } from './user-message'

const noop = () => undefined

function Labeled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      {children}
    </div>
  )
}

const work = (
  <>
    <ReasoningRow reasoning={reasoning} />
    <ToolRun run={calmRuns.settled} />
  </>
)

// ---------------------------------------------------------------------------------------------
// 2. The Turn's changes as one line

function measured({ files }: TurnChangesSummaryView): TurnChangesLineView | undefined {
  const fileCount = files.length
  if (fileCount === 0) return undefined
  return {
    fileCount,
    additions: files.reduce((sum, file) => sum + file.additions, 0),
    deletions: files.reduce((sum, file) => sum + file.deletions, 0),
    kind: files.every((file) => file.change === 'added')
      ? 'added'
      : files.every((file) => file.change === 'deleted')
        ? 'deleted'
        : 'edited',
    singlePath: fileCount === 1 ? files[0]?.path : undefined
  }
}

export const changesLine = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="No changes: the line is absent">
        <SessionTurn
          user={<UserMessage message={{ ...speedPrompt, text: 'Were all of these done on main?' }} />}
          bar={lines.settled}
          work={work}
          answer={<AssistantMessage message={{ ...speedAnswer, text: 'Yes, all on the local `main`.' }} />}
          changes={<TurnChangesLine changes={measured(changes.none)} onOpen={noop} />}
        />
      </Labeled>
      <Labeled name="One file">
        <TurnChangesLine changes={measured(changes.one)} onOpen={noop} />
      </Labeled>
      <Labeled name="Files created">
        <TurnChangesLine changes={measured(changes.created)} onOpen={noop} />
      </Labeled>
      <Labeled name="Many files">
        <TurnChangesLine changes={measured(changes.many)} onOpen={noop} />
      </Labeled>
      <Labeled name="Large counts">
        <TurnChangesLine changes={measured(changes.large)} onOpen={noop} />
      </Labeled>
      <Labeled name="Hovered or focused: the counts are this Turn's, Changes shows the workspace now">
        <TurnChangesLine changes={measured(changes.many)} onOpen={noop} tooltipOpen />
      </Labeled>
    </ChatFrame>
  )
})

// ---------------------------------------------------------------------------------------------
// 4. Tool rows and their words

/** A run titled with the drawn sentence. */
const calm = (run: ToolRunView): ToolRunView => ({ ...run, summary: calmToolRunSummary(run.calls) })

/**
 * The built sentence over each run beside the drawn one. The comma sentence is built (the settled
 * run reads the same in both); a live run's mixed tenses and "searched 3 times" are drawn only,
 * and the runs below show them.
 */
export const toolRunWording = defineFixture({
  render: () => (
    <ChatFrame>
      <table className="w-full text-left text-sm">
        <thead className="text-xs text-chat-foreground-faint">
          <tr>
            <th className="py-1 pr-4 font-normal">Built</th>
            <th className="py-1 font-normal">Drawn</th>
          </tr>
        </thead>
        <tbody>
          {Object.values(calmRuns).map((run) => (
            <tr key={run.calls.map((call) => call.id).join()}>
              <td className="py-1 pr-4 text-chat-foreground-faint">{toolRunSummary(run.calls, run.live)}</td>
              <td className="py-1">{calmToolRunSummary(run.calls)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <Labeled name="Running">
        <ToolRun run={calm(calmRuns.live)} />
      </Labeled>
      <Labeled name="Settled, one failed, opened">
        <ToolRun run={calm(calmRuns.mixed)} defaultExpanded />
      </Labeled>
    </ChatFrame>
  )
})

/** Codex commands titled by their program or script; the full line shows when a row opens. */
export const commandTitles = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col">
        {commandLines.map((command, index) => (
          <ToolLine
            key={command}
            defaultExpanded={index === 0}
            call={{
              id: command,
              kind: 'command',
              verb: 'Ran',
              target: commandTitle(command),
              status: 'succeeded',
              exitCode: 0,
              durationLabel: '2.4s',
              command
            }}
          />
        ))}
      </div>
    </ChatFrame>
  )
})

/** A created file beside an edited one, and reasoning without text that does not open. */
export const fileAndReasoningRows = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Created and edited files">
        <div className="flex flex-col">
          {fileWrites.map((write) => (
            <FileWriteLine key={write.path} write={write} />
          ))}
        </div>
      </Labeled>
      <Labeled name="Reasoning with text, then reasoning without">
        <div className="flex flex-col">
          <ReasoningRow reasoning={reasoning} />
          <EmptyReasoningLine label="Thought for 4s" />
          <EmptyReasoningLine label="Thought" />
        </div>
      </Labeled>
    </ChatFrame>
  )
})

// ---------------------------------------------------------------------------------------------
// 5. An image in the reply

function ImageReply({ open: initial = false }: { open?: boolean }) {
  const [open, setOpen] = useState(initial)
  return (
    <>
      <div className="flex flex-col">
        <AssistantMessage message={imageAnswer.before} />
        <ChatImageThumbnail image={chartImage} onOpen={() => setOpen(true)} />
        <AssistantMessage message={imageAnswer.after} showControls />
      </div>
      {open ? <ChatImagePreview image={chartImage} onClose={() => setOpen(false)} /> : null}
    </>
  )
}

export const imageThumbnail = defineFixture({
  render: () => (
    <ChatFrame>
      <ImageReply />
    </ChatFrame>
  )
})

export const imageExpanded = defineFixture({
  render: () => (
    <ChatFrame>
      <ImageReply open />
    </ChatFrame>
  )
})

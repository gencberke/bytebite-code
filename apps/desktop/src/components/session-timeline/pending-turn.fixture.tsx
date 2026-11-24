// Pending GEN-250 composites (not approved): the settled and working Turn after the owner adopted
// fullness proposals 2 and 3 on 2026-11-23. Approved fixtures (`session-turn`, `tool-run`,
// `chat-markdown`) keep their states; nothing here is wired into the app.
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
import { calmToolRunSummary, commandTitle } from './pending-turn-wording'
import { ReasoningRow } from './reasoning-row'
import { reasoning } from './timeline-samples'
import type { ToolRunView, TurnBarView } from './timeline-view'
import { toolRunSummary } from './tool-call-wording'
import { ToolLine } from './tool-line'
import { ToolRun } from './tool-run'
import { TurnWorkingLine } from './turn-activity-line'
import { TurnChangesLine } from './turn-changes-line'
import { PendingTurn, TurnLine } from './turn-line'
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

function FoldableLine({ bar, expanded: initial = false }: { bar: TurnBarView; expanded?: boolean }) {
  const [expanded, setExpanded] = useState(initial)
  return <TurnLine bar={bar} expanded={expanded} onToggle={() => setExpanded(!expanded)} />
}

/** A run titled with the proposed sentence. */
const calm = (run: ToolRunView): ToolRunView => ({ ...run, summary: calmToolRunSummary(run.calls) })

const work = (
  <>
    <ReasoningRow reasoning={reasoning} />
    <ToolRun run={calm(calmRuns.settled)} />
  </>
)

function SettledTurn({ expanded = false }: { expanded?: boolean }) {
  return (
    <PendingTurn
      user={<UserMessage message={speedPrompt} />}
      bar={lines.settled}
      work={work}
      answer={<AssistantMessage message={speedAnswer} showControls />}
      changes={<TurnChangesLine changes={changes.many} onOpen={noop} />}
      defaultExpanded={expanded}
    />
  )
}

// ---------------------------------------------------------------------------------------------
// 1. The Turn line

/** Every state of the line: live lines breathe and do not fold; settled ones are disclosures. */
export const lineStates = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Working">
        <TurnLine bar={lines.working} />
      </Labeled>
      <Labeled name="Stopping">
        <TurnLine bar={lines.stopping} />
      </Labeled>
      <Labeled name="Settled, folded">
        <FoldableLine bar={lines.settled} />
      </Labeled>
      <Labeled name="Settled, expanded">
        <FoldableLine bar={lines.settled} expanded />
      </Labeled>
      <Labeled name="Settled, long">
        <FoldableLine bar={lines.long} />
      </Labeled>
      <Labeled name="Interrupted">
        <FoldableLine bar={lines.interrupted} />
      </Labeled>
      <Labeled name="Failed">
        <FoldableLine bar={lines.failed} />
      </Labeled>
    </ChatFrame>
  )
})

export const turnSettledFolded = defineFixture({
  render: () => (
    <ChatFrame>
      <SettledTurn />
    </ChatFrame>
  )
})

export const turnSettledExpanded = defineFixture({
  render: () => (
    <ChatFrame>
      <SettledTurn expanded />
    </ChatFrame>
  )
})

export const turnWorking = defineFixture({
  render: () => (
    <ChatFrame>
      <PendingTurn
        user={<UserMessage message={speedPrompt} />}
        bar={lines.working}
        work={
          <>
            <ReasoningRow reasoning={reasoning} />
            <ToolRun run={calm(calmRuns.live)} defaultExpanded />
            <TurnWorkingLine />
          </>
        }
      />
    </ChatFrame>
  )
})

export const turnFailed = defineFixture({
  render: () => (
    <ChatFrame>
      <PendingTurn user={<UserMessage message={speedPrompt} />} bar={lines.failed} work={work} />
    </ChatFrame>
  )
})

// ---------------------------------------------------------------------------------------------
// 2. The Turn's changes as one line

export const changesLine = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="No changes: the line is absent">
        <PendingTurn
          user={<UserMessage message={{ ...speedPrompt, text: 'Were all of these done on main?' }} />}
          bar={lines.settled}
          work={work}
          answer={<AssistantMessage message={{ ...speedAnswer, text: 'Yes, all on the local `main`.' }} />}
          changes={<TurnChangesLine changes={changes.none} onOpen={noop} />}
        />
      </Labeled>
      <Labeled name="One file">
        <TurnChangesLine changes={changes.one} onOpen={noop} />
      </Labeled>
      <Labeled name="Files created">
        <TurnChangesLine changes={changes.created} onOpen={noop} />
      </Labeled>
      <Labeled name="Many files">
        <TurnChangesLine changes={changes.many} onOpen={noop} />
      </Labeled>
      <Labeled name="Large counts">
        <TurnChangesLine changes={changes.large} onOpen={noop} />
      </Labeled>
    </ChatFrame>
  )
})

// ---------------------------------------------------------------------------------------------
// 4. Tool rows and their words

/** Today's sentence over each run beside the proposed one, then the proposed runs drawn. */
export const toolRunWording = defineFixture({
  render: () => (
    <ChatFrame>
      <table className="w-full text-left text-sm">
        <thead className="text-xs text-chat-foreground-faint">
          <tr>
            <th className="py-1 pr-4 font-normal">Today</th>
            <th className="py-1 font-normal">Proposed</th>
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
      <Labeled name="Settled">
        <ToolRun run={calm(calmRuns.settled)} />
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

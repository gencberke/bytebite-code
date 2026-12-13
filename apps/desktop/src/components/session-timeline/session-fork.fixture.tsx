// Pending (GEN-67): the timeline's parts of a Session fork, in two variants each for the owner to
// compare (docs/specs/session-fork.md, "What is visible"). Nothing is built or wired yet; the
// marker and inherited-history variants are independent choices, paired here only to show them.
import type { ReactNode } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import {
  CarriedForkAbove,
  CarriedForkLead,
  ForkMarkerLine,
  ForkMarkerWell,
  ForkReplyAction,
  ForkReplyMenu,
  InheritedHistoryFold
} from './session-fork'
import {
  carriedFork,
  carryingMessage,
  forkMarkers,
  forkOwnTurn,
  inheritedTurns,
  sourceTitle
} from './session-fork-samples'
import { carriedForkUncertainNote } from './session-fork-wording'
import type { ForkMarkerView } from './session-fork-view'
import { SessionTurn } from './session-turn'
import { bars, settledRun } from './timeline-samples'
import type { AssistantMessageView, TurnBarView, UserMessageView } from './timeline-view'
import { ToolRun } from './tool-run'
import { UserMessage } from './user-message'

const noop = () => {}

/** Names the state a block shows; the gallery's own caption, not product copy. */
function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-muted-foreground">{name}</p>
      {children}
    </div>
  )
}

/** A settled Turn with its reply; `actions` follow the reply's Copy and time; `inherited` keeps only the time. */
function Turn({
  turn,
  bar = { ...bars.completed, model: 'Opus 5.5' },
  inherited = false,
  actions
}: {
  turn: { user: UserMessageView; answer: AssistantMessageView }
  bar?: TurnBarView
  inherited?: boolean
  actions?: ReactNode
}) {
  return (
    <SessionTurn
      user={<UserMessage message={turn.user} />}
      bar={bar}
      work={<ToolRun run={settledRun} />}
      answer={<AssistantMessage message={turn.answer} showControls actions={actions} inherited={inherited} />}
    />
  )
}

const [firstTurn, forkPointTurn] = inheritedTurns as [(typeof inheritedTurns)[number], (typeof inheritedTurns)[number]]

// 1. Fork from this response on a settled reply.

/**
 * Variant A (recommended): its own quiet icon after Copy and the time, shown while the reply is hovered or
 * focused (Tab reaches it; its name is the tooltip), the wait mark while the fork is created, and
 * absent where the Turn is no fork point or the row is inherited.
 */
export const replyActionA = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="At rest: hidden until the reply is hovered or focused">
        <Turn turn={forkPointTurn} actions={<ForkReplyAction view={{ state: 'ready' }} onFork={noop} />} />
      </State>
      <State name="Hovered or focused">
        <Turn turn={forkPointTurn} actions={<ForkReplyAction view={{ state: 'ready' }} onFork={noop} revealed />} />
      </State>
      <State name="Busy while the fork is created">
        <Turn turn={forkPointTurn} actions={<ForkReplyAction view={{ state: 'busy' }} onFork={noop} />} />
      </State>
      <State name="Not a fork point: a stopped Turn keeps Copy only">
        <Turn turn={forkPointTurn} bar={bars.interrupted} />
      </State>
      <State name="Inherited row in a fork: the time, no actions">
        <Turn turn={forkPointTurn} inherited />
      </State>
    </ChatFrame>
  )
})

/**
 * Variant B: one More actions control after Copy and the time whose menu holds Fork from this response, so the
 * row stays one icon as replies gain actions. Enter or Space opens the menu; arrows reach the item.
 */
export const replyActionB = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="At rest: hidden until the reply is hovered or focused">
        <Turn turn={forkPointTurn} actions={<ForkReplyMenu view={{ state: 'ready' }} onFork={noop} />} />
      </State>
      <State name="Hovered or focused, menu open">
        <div className="pb-12">
          <Turn
            turn={forkPointTurn}
            actions={<ForkReplyMenu view={{ state: 'ready' }} onFork={noop} revealed defaultOpen />}
          />
        </div>
      </State>
      <State name="Busy while the fork is created">
        <Turn turn={forkPointTurn} actions={<ForkReplyMenu view={{ state: 'busy' }} onFork={noop} />} />
      </State>
      <State name="Not a fork point: a stopped Turn keeps Copy only">
        <Turn turn={forkPointTurn} bar={bars.interrupted} />
      </State>
      <State name="Inherited row in a fork: the time, no actions">
        <Turn turn={forkPointTurn} inherited />
      </State>
    </ChatFrame>
  )
})

// 2. The fork marker, in the fork and in its source.

function Markers({ Marker }: { Marker: typeof ForkMarkerLine }) {
  const states: [string, ForkMarkerView][] = [
    ['In the fork, source present', forkMarkers.fromSource],
    ['In the fork, source deleted', forkMarkers.fromDeleted],
    ['In the source, fork present', forkMarkers.toFork],
    ['In the source, fork deleted', forkMarkers.toDeleted]
  ]
  return (
    <ChatFrame>
      {states.map(([name, marker]) => (
        <State key={name} name={name}>
          <Marker marker={marker} onOpen={noop} />
        </State>
      ))}
    </ChatFrame>
  )
}

/** Variant A (recommended): one faint line with Open inline, as the usage-limit line (GEN-72). */
export const markerA = defineFixture({ render: () => <Markers Marker={ForkMarkerLine} /> })

/** Variant B: a well that marks the boundary, with Open and a line saying which Turns are whose. */
export const markerB = defineFixture({ render: () => <Markers Marker={ForkMarkerWell} /> })

/** Both marker variants in a narrow conversation (the side panel open at the minimum width). */
export const markerNarrow = defineFixture({
  render: () => (
    <div className="flex w-96 flex-col gap-6 bg-chat-canvas px-4 py-6 text-chat-foreground">
      <State name="A, in the fork">
        <ForkMarkerLine marker={forkMarkers.fromSource} onOpen={noop} />
      </State>
      <State name="A, in the source">
        <ForkMarkerLine marker={forkMarkers.toFork} onOpen={noop} />
      </State>
      <State name="B, in the fork">
        <ForkMarkerWell marker={forkMarkers.fromSource} onOpen={noop} />
      </State>
      <State name="B, in the source">
        <ForkMarkerWell marker={forkMarkers.toFork} onOpen={noop} />
      </State>
    </div>
  )
})

// 3. Inherited history in a fork: unsent with an empty composer, and bound with its own Turns.

/** Variant A (recommended): inherited Turns read as ordinary Turns without reply actions. */
function InheritedPlain() {
  return (
    <>
      <Turn turn={firstTurn} inherited />
      <Turn turn={forkPointTurn} inherited />
    </>
  )
}

/** Variant B: Turns before the fork point fold behind one line; the fork point stays open. */
function InheritedFolded() {
  return (
    <>
      <InheritedHistoryFold count={1} sourceTitle={sourceTitle}>
        <Turn turn={firstTurn} inherited />
      </InheritedHistoryFold>
      <Turn turn={forkPointTurn} inherited />
    </>
  )
}

const ownTurn = <Turn turn={forkOwnTurn} actions={<ForkReplyAction view={{ state: 'ready' }} onFork={noop} />} />

/** Variant A, unsent: the source's Turns, the marker and an empty composer. */
export const inheritedUnsentA = defineFixture({
  render: () => (
    <ChatFrame>
      <InheritedPlain />
      <ForkMarkerLine marker={forkMarkers.fromSource} onOpen={noop} />
      <ComposerDemo />
    </ChatFrame>
  )
})

/** Variant A, bound: the fork's own Turn after the marker, a fork point of its own. */
export const inheritedBoundA = defineFixture({
  render: () => (
    <ChatFrame>
      <InheritedPlain />
      <ForkMarkerLine marker={forkMarkers.fromSource} onOpen={noop} />
      {ownTurn}
      <ComposerDemo />
    </ChatFrame>
  )
})

/** Variant B, unsent: earlier Turns folded, the fork point open, the boundary well, the composer. */
export const inheritedUnsentB = defineFixture({
  render: () => (
    <ChatFrame>
      <InheritedFolded />
      <ForkMarkerWell marker={forkMarkers.fromSource} onOpen={noop} />
      <ComposerDemo />
    </ChatFrame>
  )
})

/** Variant B, bound. */
export const inheritedBoundB = defineFixture({
  render: () => (
    <ChatFrame>
      <InheritedFolded />
      <ForkMarkerWell marker={forkMarkers.fromSource} onOpen={noop} />
      {ownTurn}
      <ComposerDemo />
    </ChatFrame>
  )
})

// 6. The source's message that carried a fork brought back.

const longCarried = {
  forkTitle: 'Ledger migration plan with batching by account and a consistency check after each batch fork'
}

const uncertain: UserMessageView = {
  ...carryingMessage,
  delivery: 'uncertain',
  deliveryNote: carriedForkUncertainNote(carriedFork)
}

/**
 * Variant A (recommended): the line opens the bubble before any Skills, as a sent message names
 * its Skills. It is text only; the fork opens from its marker. Uncertain delivery keeps the
 * message's own receipt, which says the context is not sent again.
 */
export const carriedLineA = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Delivered">
        <UserMessage message={carryingMessage} lead={<CarriedForkLead carried={carriedFork} />} />
      </State>
      <State name="Delivered, with a Skill">
        <UserMessage
          message={{ ...carryingMessage, skills: ['code-review'] }}
          lead={<CarriedForkLead carried={carriedFork} />}
        />
      </State>
      <State name="Delivery uncertain">
        <UserMessage message={uncertain} lead={<CarriedForkLead carried={carriedFork} />} />
      </State>
      <State name="A long fork title wraps">
        <UserMessage message={carryingMessage} lead={<CarriedForkLead carried={longCarried} />} />
      </State>
    </ChatFrame>
  )
})

/** Variant B: the line above the bubble, where a message's attachments sit. */
export const carriedLineB = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Delivered">
        <UserMessage message={carryingMessage} attachments={<CarriedForkAbove carried={carriedFork} />} />
      </State>
      <State name="Delivered, with a Skill">
        <UserMessage
          message={{ ...carryingMessage, skills: ['code-review'] }}
          attachments={<CarriedForkAbove carried={carriedFork} />}
        />
      </State>
      <State name="Delivery uncertain">
        <UserMessage message={uncertain} attachments={<CarriedForkAbove carried={carriedFork} />} />
      </State>
      <State name="A long fork title wraps">
        <UserMessage message={carryingMessage} attachments={<CarriedForkAbove carried={longCarried} />} />
      </State>
    </ChatFrame>
  )
})

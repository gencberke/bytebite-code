// Pending (GEN-73): the composer's Compact/Keep choice on a stale Session, in two variants for the
// owner to compare (docs/specs/idle-compaction.md, "What is visible"). Nothing is built or wired:
// the choice here is local state, and Send's name and tooltip follow it.
import { useState, type ReactNode } from 'react'
import { CompactionNotice } from '@/components/session-timeline/compaction-notice'
import { compactionNotices } from '@/components/session-timeline/compaction-notice-samples'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { CompactChoiceChip, CompactChoiceLine, compactSendLabel, type CompactChoice } from './compact-choice'
import { ComposerDemo } from './composer-demo'
import type { QueuedMessageView } from './composer-view'

const draft = 'Pick up the ledger migration where we left off.'
const tokensLabel = '245k'

function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-muted-foreground">{name}</p>
      {children}
    </div>
  )
}

/** The composer of a stale Session with the variant's choice, which switches as it would. */
function StaleComposer({
  variant,
  initial = 'compact',
  menuOpen
}: {
  variant: 'chip' | 'line'
  initial?: CompactChoice
  menuOpen?: boolean
}) {
  const [choice, setChoice] = useState<CompactChoice>(initial)
  const view = { tokensLabel, choice }
  return variant === 'chip' ? (
    <ComposerDemo
      draft={draft}
      sendLabel={compactSendLabel(view)}
      beforeSend={<CompactChoiceChip view={view} onChoiceChange={setChoice} defaultOpen={menuOpen} />}
    />
  ) : (
    <ComposerDemo
      draft={draft}
      sendLabel={compactSendLabel(view)}
      draftLead={<CompactChoiceLine view={view} onChoiceChange={setChoice} />}
    />
  )
}

/** A narrow conversation, as with the side panel open at the window's minimum width. */
function Narrow({ children }: { children: ReactNode }) {
  return <div className="w-96 bg-chat-canvas px-4 py-6 text-chat-foreground">{children}</div>
}

const queuedBehind: QueuedMessageView[] = [
  {
    id: 'queued-behind-compaction',
    text: draft,
    settingsLabel: 'Opus 5.5 · High · Ask',
    note: 'Starts when the compaction finishes',
    steerUnavailable: 'Wait for context compaction to finish before steering.'
  }
]

/** Compact and send placed the compaction; the message waits behind it and cannot steer into it. */
function QueuedBehindCompaction() {
  return (
    <>
      <CompactionNotice view={{ ...compactionNotices.running, trigger: 'onReturn' }} />
      <ComposerDemo turn="working" canSteer queued={queuedBehind} />
    </>
  )
}

/**
 * Variant A (recommended): a chip on the foot's track, "Compact 245k" or "Keep 245k", that opens
 * the choice like the work mode and model chips. Send's tooltip and name read "Compact and send"
 * while Compact is chosen. Narrow, the other chips drop to their glyphs and this label stays.
 */
export const chipA = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Stale, Compact chosen (Send: Compact and send)">
        <StaleComposer variant="chip" />
      </State>
      <State name="Stale, Keep chosen (Send as usual)">
        <StaleComposer variant="chip" initial="keep" />
      </State>
      <State name="Not stale: no choice">
        <ComposerDemo draft={draft} />
      </State>
      <State name="A message queued behind the running compaction">
        <QueuedBehindCompaction />
      </State>
    </ChatFrame>
  )
})

/** Variant A, the chip's choice open. */
export const chipAOpen = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="h-40" />
      <StaleComposer variant="chip" menuOpen />
    </ChatFrame>
  )
})

/** Variant A in a narrow composer: the other chips drop to their glyphs; the choice keeps its label. */
export const chipANarrow = defineFixture({
  render: () => (
    <Narrow>
      <StaleComposer variant="chip" />
    </Narrow>
  )
})

/**
 * Variant B: a line opening the draft's column, "245k tokens of history", with Compact and Keep
 * as a segmented control, so both choices show before Send. It wraps when narrow.
 */
export const lineB = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Stale, Compact chosen (Send: Compact and send)">
        <StaleComposer variant="line" />
      </State>
      <State name="Stale, Keep chosen (Send as usual)">
        <StaleComposer variant="line" initial="keep" />
      </State>
      <State name="Not stale: no choice">
        <ComposerDemo draft={draft} />
      </State>
      <State name="A message queued behind the running compaction">
        <QueuedBehindCompaction />
      </State>
    </ChatFrame>
  )
})

/** Variant B in a narrow composer. */
export const lineBNarrow = defineFixture({
  render: () => (
    <Narrow>
      <StaleComposer variant="line" />
    </Narrow>
  )
})

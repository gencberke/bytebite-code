// Pending (GEN-67): a fork brought back, staged in the source's composer, in two variants for the
// owner to compare (docs/specs/session-fork.md, "What is visible"). Nothing is built or wired yet.
// Remove follows open question 3 (recommended, not decided).
import { useEffect, useRef, type ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ComposerDemo } from './composer-demo'
import { StagedTransferPill, StagedTransferTray, stagedTransferPlaceholder } from './fork-transfer'
import { transferBudgetRefusal, type StagedTransferView } from './fork-transfer-view'

const staged: StagedTransferView = { forkTitle: 'Ledger migration plan fork', turnsLabel: '2 Turns' }
const refusal = transferBudgetRefusal('Ledger migration plan')
const draft = 'Given what the fork found, keep row-count batches.'
const noop = () => {}

function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-muted-foreground">{name}</p>
      {children}
    </div>
  )
}

/**
 * Presses Enter once in the composer it holds, so a refused Send shows its reason in the
 * composer's own refusal line, where the app shows it; fixture support only.
 */
function AfterEnter({ children }: { children: ReactNode }) {
  const frame = useRef<HTMLDivElement>(null)
  useEffect(() => {
    frame.current
      ?.querySelector('textarea')
      ?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
  }, [])
  return <div ref={frame}>{children}</div>
}

function Pill({ removable = true }: { removable?: boolean }) {
  return <StagedTransferPill view={staged} onRemove={removable ? noop : undefined} />
}

function Tray({ removable = true }: { removable?: boolean }) {
  return <StagedTransferTray view={staged} onRemove={removable ? noop : undefined} />
}

/** Variant A (recommended): a pill in the draft's column, beside where attachments and Skills sit. */
export const stagedPillA = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Staged, with Remove (open question 3)">
        <ComposerDemo placeholder={stagedTransferPlaceholder} draftLead={<Pill />} />
      </State>
      <State name="Staged, without Remove">
        <ComposerDemo placeholder={stagedTransferPlaceholder} draftLead={<Pill removable={false} />} />
      </State>
      <State name="Staged, with a draft">
        <ComposerDemo draft={draft} draftLead={<Pill />} />
      </State>
      <State name="Send refused for budget, the draft kept (the composer's refusal line)">
        <AfterEnter>
          <ComposerDemo draft={draft} disabledReason={refusal} draftLead={<Pill />} />
        </AfterEnter>
      </State>
    </ChatFrame>
  )
})

/** Variant B: a tray on top of the card, as the queue's, saying in words what goes with Send. */
export const stagedTrayB = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Staged, with Remove (open question 3)">
        <ComposerDemo placeholder={stagedTransferPlaceholder} tray={<Tray />} />
      </State>
      <State name="Staged, without Remove">
        <ComposerDemo placeholder={stagedTransferPlaceholder} tray={<Tray removable={false} />} />
      </State>
      <State name="Staged, with a draft">
        <ComposerDemo draft={draft} tray={<Tray />} />
      </State>
      <State name="Send refused for budget, the draft kept (the composer's refusal line)">
        <AfterEnter>
          <ComposerDemo draft={draft} disabledReason={refusal} tray={<Tray />} />
        </AfterEnter>
      </State>
    </ChatFrame>
  )
})

/** Both variants in a narrow composer (the side panel open at the minimum width). */
export const stagedNarrow = defineFixture({
  render: () => (
    <div className="flex w-96 flex-col gap-6 bg-chat-canvas px-4 py-6 text-chat-foreground">
      <State name="A, with a draft">
        <ComposerDemo draft={draft} draftLead={<Pill />} />
      </State>
      <State name="B, with a draft">
        <ComposerDemo draft={draft} tray={<Tray />} />
      </State>
    </div>
  )
})

// Pending (GEN-67): a fork brought back, staged in the source's composer, in two variants for the
// owner to compare (docs/specs/session-fork.md, "What is visible"). Nothing is built or wired yet.
// Remove follows open question 3 (recommended, not decided).
import type { ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ComposerDemo } from './composer-demo'
import { StagedTransferPill, StagedTransferTray, stagedTransferPlaceholder } from './fork-transfer'
import type { StagedTransferView } from './fork-transfer-view'

const staged: StagedTransferView = { forkTitle: 'Ledger migration plan fork', turnsLabel: '2 Turns' }
const refused: StagedTransferView = {
  ...staged,
  refusal:
    'Ledger migration plan has too little context left to bring this fork back. Compact it or start a new Session.'
}
const noop = () => {}

function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-muted-foreground">{name}</p>
      {children}
    </div>
  )
}

/** Variant A (recommended): a pill in the draft's column, beside where attachments and Skills sit. */
export const stagedPillA = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Staged, with Remove (open question 3)">
        <ComposerDemo
          placeholder={stagedTransferPlaceholder}
          draftLead={<StagedTransferPill view={staged} onRemove={noop} />}
        />
      </State>
      <State name="Staged, without Remove">
        <ComposerDemo placeholder={stagedTransferPlaceholder} draftLead={<StagedTransferPill view={staged} />} />
      </State>
      <State name="Send refused for budget, the draft kept">
        <ComposerDemo
          draft="Given what the fork found, keep row-count batches."
          draftLead={<StagedTransferPill view={refused} onRemove={noop} />}
        />
      </State>
    </ChatFrame>
  )
})

/** Variant B: a tray on top of the card, as the queue's, saying in words what goes with Send. */
export const stagedTrayB = defineFixture({
  render: () => (
    <ChatFrame>
      <State name="Staged, with Remove (open question 3)">
        <ComposerDemo
          placeholder={stagedTransferPlaceholder}
          tray={<StagedTransferTray view={staged} onRemove={noop} />}
        />
      </State>
      <State name="Staged, without Remove">
        <ComposerDemo placeholder={stagedTransferPlaceholder} tray={<StagedTransferTray view={staged} />} />
      </State>
      <State name="Send refused for budget, the draft kept">
        <ComposerDemo
          draft="Given what the fork found, keep row-count batches."
          tray={<StagedTransferTray view={refused} onRemove={noop} />}
        />
      </State>
    </ChatFrame>
  )
})

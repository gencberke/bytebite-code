// Design (approved 2026-11-21): the pill composer (layout B, capsules) in a running session's main states.
import type { ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { contextUsage, contextUsageCritical, multilineDraft } from './composer-samples'
import { PillSessionComposer } from './pill-composer-demo'

function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-3">
      <h3 className="px-2 text-xs text-chat-foreground-faint">{name}</h3>
      {children}
    </section>
  )
}

export const session = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="h-72" />
      <State name="Empty">
        <PillSessionComposer usage={contextUsage} />
      </State>
      <State name="Draft, in a worktree">
        <PillSessionComposer
          usage={contextUsage}
          draft="Make the composer a pill with the controls underneath."
          branch="composer-redesign"
          worktree
        />
      </State>
      <State name="Wrapped draft">
        <PillSessionComposer usage={contextUsage} draft={multilineDraft} />
      </State>
      <State name="Working, context nearly full">
        <PillSessionComposer turn="working" usage={contextUsageCritical} />
      </State>
    </ChatFrame>
  )
})

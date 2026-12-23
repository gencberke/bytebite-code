import type { ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { Popover, PopoverAnchor } from '@/components/ui/popover'
import { QuoteEditor } from './quote-editor'

const passage =
  'Open Settings → General → App updates and choose Update & restart. The install and the restart check run in the live app, and your drafts stay where they are.'

function OverPassage({ children }: { children: ReactNode }) {
  return (
    <ChatFrame>
      <div className="h-96" />
      <Popover open>
        <PopoverAnchor asChild>
          <p>{passage}</p>
        </PopoverAnchor>
        {children}
      </Popover>
    </ChatFrame>
  )
}

const keep = { save: () => true, close: () => undefined }

/** Pending GEN-365. Ask in chat, before anything is typed. */
export const asking = defineFixture({
  render: () => (
    <OverPassage>
      <QuoteEditor quote={passage} {...keep} />
    </OverPassage>
  )
})

/** Pending GEN-365. The field has grown with its text. */
export const editingLongComment = defineFixture({
  render: () => (
    <OverPassage>
      <QuoteEditor
        quote={passage}
        initial={
          'Does the restart wait for a Turn that is still working?\n\nIf it does, say what the user sees while it waits, and what happens to a queued message.'
        }
        {...keep}
      />
    </OverPassage>
  )
})

/** Pending GEN-365. A passage too long to send says so in place. */
export const passageTooLong = defineFixture({
  render: () => (
    <OverPassage>
      <QuoteEditor quote={`${passage} `.repeat(210)} {...keep} />
    </OverPassage>
  )
})

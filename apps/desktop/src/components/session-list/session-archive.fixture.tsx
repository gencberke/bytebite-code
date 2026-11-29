// Design (pending, GEN-45): archiving from the Session menu, the engine's refusal shown where the
// user is, and an archived Session opened to read, its composer waiting for a restore. Built from
// the existing composites for the owner's review; the approved menu fixtures stay as they were.
import { useState } from 'react'
import { Composer } from '@/components/composer/composer'
import { composerBlockText } from '@/components/composer/composer-availability'
import { sessionOptionsFixedReason } from '@/components/composer/composer-view'
import { codexModels } from '@/components/composer/composer-samples'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { providers, sessions } from './session-list-samples'
import { SessionMenuButton } from './session-menu'
import { SessionRow } from './session-row'

const actions = {
  onRename: () => undefined,
  onTogglePin: () => undefined,
  onToggleUnread: () => undefined,
  onArchive: () => undefined,
  onDelete: () => undefined
}

/** The row's "···" menu with Archive in its own group before Delete; right-click shows the same list. */
export const menuWithArchive = defineFixture({
  render: () => (
    <SidebarFrame>
      <div className="h-80">
        <SessionRow
          session={sessions.designReference}
          actions={
            <SessionMenuButton
              title={sessions.designReference.title}
              view={{ pinned: true, unread: false }}
              actions={actions}
              defaultOpen
            />
          }
        />
      </div>
    </SidebarFrame>
  )
})

/** The engine refused: the reason shows where the user is, as other sidebar action failures do. */
export const archiveRefused = defineFixture({
  render: () => (
    <ChatFrame>
      <ActionErrorNotice error="This Session has a working Turn. Stop it or wait for it to finish, then archive." />
    </ChatFrame>
  )
})

function ArchivedComposer() {
  const [draft, setDraft] = useState('')
  return (
    <Composer
      draft={draft}
      onDraftChange={setDraft}
      turn="idle"
      sendMode="send"
      disabledReason={composerBlockText({ kind: 'archived' })}
      readOnly
      onRestore={() => undefined}
      trailingControls={
        <ModelOptionsPicker
          provider={providers.codex}
          models={codexModels}
          modelId="codex-large"
          effort={{ valueId: 'medium', defaultId: 'medium' }}
          options={[]}
          disabledReason={sessionOptionsFixedReason}
          onModelChange={() => {}}
          onEffortChange={() => {}}
          onFastChange={() => {}}
          onOptionChange={() => {}}
        />
      }
      onSend={() => undefined}
      onStop={() => undefined}
    />
  )
}

/** An archived Session opened from Settings: its history reads, and the composer offers Restore. */
export const restoreBeforeSending = defineFixture({
  render: () => (
    <ChatFrame>
      <ArchivedComposer />
    </ChatFrame>
  )
})

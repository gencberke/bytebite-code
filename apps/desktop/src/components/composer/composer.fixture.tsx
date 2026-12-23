import { useState, type CSSProperties, type ReactNode } from 'react'
import { providers } from '@/components/session-list/session-list-samples'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ComposerDemo, FixedModelPicker } from './composer-demo'
import { SessionReferenceProvider } from './session-reference'
import { withSessionReferences } from '@/lib/session-reference-text'
import { UserMessage } from '@/components/session-timeline/user-message'
import {
  attachments as sampleAttachments,
  codexModels,
  draftImages,
  failedThumbnailAttachments,
  fileMentionSamples,
  imageDraft,
  mixedDraftAttachments,
  multilineDraft,
  providerSlashMenu,
  queuedMessages
} from './composer-samples'
import { ModelOptionsPicker } from './model-options-picker'
import { stagedComment } from '../changes-panel/changes-samples'
import { CardComposer } from './card-composer'
import { ProviderUpdatingNotice, ProviderVersionNotice } from '@/components/session-timeline/state-notices'
import { sessionOptionsFixedReason, type ComposerTurnState, type SlashMenuView } from './composer-view'
import { SlashMenuVariant, type SlashMenuDesign } from './slash-menu-variants-demo'

/** Leaves room above the composer, where its menus open. */
function ComposerFrame({ children, menuRoom }: { children: ReactNode; menuRoom?: boolean }) {
  return (
    <ChatFrame>
      {menuRoom ? <div className="h-96" /> : null}
      {children}
    </ChatFrame>
  )
}

export const idleEmpty = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo />
    </ComposerFrame>
  )
})

/** Pending GEN-366. The same Session link in a sent message and the next draft. */
export const sessionReference = defineFixture({
  render: () => (
    <SessionReferenceProvider
      source={{
        read: () => ({ sessions: [{ id: 'review', title: 'Review the queue recovery fix' }] }),
        subscribe: () => () => {}
      }}
      onOpen={() => {}}
    >
      <ComposerFrame>
        <UserMessage
          message={{
            text: withSessionReferences('Check the retry path here.', ['review']),
            timeLabel: '3:42 PM',
            delivery: 'sent'
          }}
        />
        <ComposerDemo draft={withSessionReferences('Does this also cover a restart?', ['review'])} />
      </ComposerFrame>
    </SessionReferenceProvider>
  )
})

export const idleMultilineDraft = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo draft={multilineDraft} />
    </ComposerFrame>
  )
})

export const workingStop = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo turn="working" />
    </ComposerFrame>
  )
})

/** A working Codex Turn with nothing queued: Stop holds the send slot (native parity's working composer). */
export const workingCodex = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo turn="working" codex />
    </ComposerFrame>
  )
})

export const workingQueueAndSteer = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo turn="working" canSteer queued={queuedMessages} draft="Use the secondary token for counts." />
    </ComposerFrame>
  )
})

export const workingQueueWithoutSteer = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo turn="working" queued={queuedMessages.slice(0, 1)} />
    </ComposerFrame>
  )
})

export const stopping = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo turn="stopping" />
    </ComposerFrame>
  )
})

export const sendDisabled = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo draft="Retry the last step." disabledReason="The provider is not connected." />
    </ComposerFrame>
  )
})

export const attachments = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo attachments={sampleAttachments} draft="What differs between these two screenshots?" />
    </ComposerFrame>
  )
})

// GEN-281: the draft reads at the reading size, and attachments share the text's leading edge.
export const imageDraftThumbnails = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo attachments={draftImages} draft={imageDraft} />
    </ComposerFrame>
  )
})

export const mixedFileAndImageDraft = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo attachments={mixedDraftAttachments} draft="Compare the decisions with both screenshots." />
    </ComposerFrame>
  )
})

export const thumbnailFailed = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo attachments={failedThumbnailAttachments} draft="The scan could not be pictured; it still sends." />
    </ComposerFrame>
  )
})

/**
 * An Appearance text size for this frame alone. The sizes derive from `--ui-font-size` on the
 * root (main.css), so the frame restates them to scale without touching other fixture states.
 */
function TextSize({ px, children }: { px: number; children: ReactNode }) {
  const sizes = {
    '--ui-font-size': `${px}px`,
    '--text-row': 'var(--ui-font-size)',
    '--text-sm': 'var(--ui-font-size)',
    '--text-reading': 'calc(var(--ui-font-size) + 1px)',
    '--text-xs': 'calc(var(--ui-font-size) - 2px)'
  } as CSSProperties
  return <div style={sizes}>{children}</div>
}

export const imageDraftSmallestText = defineFixture({
  render: () => (
    <TextSize px={13}>
      <ComposerFrame>
        <ComposerDemo attachments={draftImages} draft={imageDraft} />
      </ComposerFrame>
    </TextSize>
  )
})

export const imageDraftLargestText = defineFixture({
  render: () => (
    <TextSize px={16}>
      <ComposerFrame>
        <ComposerDemo attachments={draftImages} draft={imageDraft} />
      </ComposerFrame>
    </TextSize>
  )
})

export const singleLineSmallestText = defineFixture({
  render: () => (
    <TextSize px={13}>
      <ComposerFrame>
        <ComposerDemo draft="Run the checks." />
      </ComposerFrame>
    </TextSize>
  )
})

export const singleLineLargestText = defineFixture({
  render: () => (
    <TextSize px={16}>
      <ComposerFrame>
        <ComposerDemo draft="Run the checks." />
      </ComposerFrame>
    </TextSize>
  )
})

export const fullAccess = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo modeId="full" />
    </ComposerFrame>
  )
})

export const runtimeModeMenuOpen = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo open="modes" />
    </ComposerFrame>
  )
})

export const modelPickerOpen = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo open="models" />
    </ComposerFrame>
  )
})

export const effortPanelOpen = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo open="effort" />
    </ComposerFrame>
  )
})

export const codexSessionEffortPanel = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo codex open="effort" />
    </ComposerFrame>
  )
})

export const frozenModelOptions = defineFixture({
  render: () => (
    <ComposerFrame>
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
    </ComposerFrame>
  )
})

export const slashMenuOpen = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo draft="/" />
    </ComposerFrame>
  )
})

export const slashMenuFiltered = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo draft="/re" />
    </ComposerFrame>
  )
})

export const skillPills = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo
        skills={[
          { id: 'code-review', label: 'Code Review' },
          { id: 'write-tests', label: 'Write Tests' }
        ]}
        draft="Focus on the backpressure change."
      />
    </ComposerFrame>
  )
})

// GEN-75: the provider's own commands and Skills. Wired and recommended: two-line rows with the
// source on the right, Commands then Skills, the highlighted row's hint in a footer, one muted
// line for a list without rows with Retry as an option, and a chosen command as plain text.
const providerMenu = (draft: string, menu: SlashMenuView = providerSlashMenu) =>
  defineFixture({
    render: () => (
      <ComposerFrame menuRoom>
        <ComposerDemo draft={draft} slashMenu={menu} />
      </ComposerFrame>
    )
  })

export const providerMenuOpen = providerMenu('/')
export const providerMenuSkillHint = providerMenu('/code')
export const providerMenuSkillsInText = providerMenu('Check the parser change /re')
export const providerMenuNoMatch = providerMenu('/deploy')
export const providerMenuLoading = providerMenu('/', { items: [], status: 'Loading commands…' })
export const providerMenuFailed = providerMenu('/', {
  items: [],
  status: 'Claude Code could not list its commands.',
  onRetry: () => {}
})
export const providerMenuUnavailable = providerMenu('/', {
  items: [],
  status: 'Claude Code is not signed in; run claude /login in a terminal.'
})
export const providerMenuEmpty = providerMenu('/', {
  items: [],
  status: 'Codex lists no commands or Skills in this folder.'
})
export const providerCommandInserted = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo draft="/compact keep the API decisions" slashMenu={providerSlashMenu} />
    </ComposerFrame>
  )
})
export const providerSkillPills = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo
        slashMenu={providerSlashMenu}
        skills={[
          { id: 'skill:code-review', label: 'code-review' },
          { id: 'skill:write-tests', label: 'write-tests' },
          {
            id: 'skill:release-tools:prepare-the-quarterly-release-notes-and-changelog-for-every-package-in-the-monorepo-workspace',
            label:
              'release-tools:prepare-the-quarterly-release-notes-and-changelog-for-every-package-in-the-monorepo-workspace'
          }
        ]}
        draft="Focus on the backpressure change."
      />
    </ComposerFrame>
  )
})

// Pending (GEN-75), for comparison, drawn by fixture support rather than the product menu: row
// B, one line with a source badge; row C, the hint as the second line and the source as an icon.
const providerMenuVariant = (
  design: SlashMenuDesign,
  menu: Pick<SlashMenuView, 'items' | 'status'> = providerSlashMenu
) =>
  defineFixture({
    render: () => (
      <ComposerFrame menuRoom>
        <SlashMenuVariant items={menu.items} status={menu.status} design={design}>
          {/* The caret after a space keeps the product menu closed under the variant. */}
          <ComposerDemo draft="/ " />
        </SlashMenuVariant>
      </ComposerFrame>
    )
  })
export const providerMenuRowB = providerMenuVariant({ row: 'b' })
export const providerMenuRowC = providerMenuVariant({ row: 'c' })
// Pending (GEN-75), for comparison: sections B, Skills grouped by source; sections C, one flat list.
export const providerMenuSectionsB = providerMenuVariant({ sections: 'b' })
export const providerMenuSectionsC = providerMenuVariant({ sections: 'c' })
// Pending (GEN-75), for comparison: states B, placeholder rows while loading; states C, an
// "Updating" marker while the earlier list stays.
export const providerMenuStatesB = providerMenuVariant({ states: 'b' }, { items: [], status: 'Loading commands…' })
export const providerMenuStatesC = providerMenuVariant({ states: 'c' }, { ...providerSlashMenu, status: 'Updating…' })

/** The composer of a started Codex session today: no attachments, commands or queue yet. */
function CodexSessionComposer({
  turn = 'idle',
  draft: initialDraft = '',
  disabledReason,
  pending,
  readOnly,
  newSession
}: {
  turn?: ComposerTurnState
  draft?: string
  disabledReason?: string
  pending?: boolean
  readOnly?: boolean
  newSession?: boolean
}) {
  const [draft, setDraft] = useState(initialDraft)
  return (
    <CardComposer
      draft={draft}
      onDraftChange={setDraft}
      turn={turn}
      sendMode="send"
      disabledReason={disabledReason}
      pending={pending}
      readOnly={readOnly}
      onStartNewSession={newSession ? () => undefined : undefined}
      model={<FixedModelPicker />}
      onSend={() => undefined}
      onStop={() => undefined}
    />
  )
}

export const codexSessionIdle = defineFixture({
  render: () => (
    <ComposerFrame>
      <CodexSessionComposer />
    </ComposerFrame>
  )
})

export const codexSessionWorkingDraft = defineFixture({
  render: () => (
    <ComposerFrame>
      <CodexSessionComposer
        turn="working"
        draft="Also check the dark theme."
        disabledReason="Wait for this turn to finish, or stop it"
      />
    </ComposerFrame>
  )
})

export const codexSessionPendingSend = defineFixture({
  render: () => (
    <ComposerFrame>
      <CodexSessionComposer draft="Keep this message once." disabledReason="Sending…" pending />
    </ComposerFrame>
  )
})

export const codexSessionReleasingTurn = defineFixture({
  render: () => (
    <ComposerFrame>
      <CodexSessionComposer draft="Are you there?" disabledReason="Cleaning up after the last turn…" pending />
    </ComposerFrame>
  )
})

export const codexSessionCannotContinue = defineFixture({
  render: () => (
    <ComposerFrame>
      <CodexSessionComposer
        disabledReason="This session started before conversations could be resumed, so it cannot continue."
        readOnly
        newSession
      />
    </ComposerFrame>
  )
})

// The selected provider's version and updates (GEN-137, approved by the owner on 2026-11-20). The notice sits
// above the composer, where today's version notice is; the engine words the message (GEN-136).
export const versionRefused = defineFixture({
  render: () => (
    <ComposerFrame>
      <ProviderVersionNotice
        provider="Codex"
        compatibility="broken"
        message="Codex 0.160.1 is incompatible with ByteBite Code. Install Codex 0.167.0 or newer."
        updateVersion="0.170.0"
        onUpdate={() => undefined}
      />
      <CodexSessionComposer
        draft="Add idempotency keys to the payments handler."
        disabledReason="Install a compatible Codex version before sending"
      />
    </ComposerFrame>
  )
})

export const versionWarning = defineFixture({
  render: () => (
    <ComposerFrame>
      <ProviderVersionNotice
        provider="Codex"
        compatibility="unsupported"
        message="Codex 0.150.0 is outside the supported range. Install Codex 0.167.0 or newer."
        updateVersion="0.170.0"
        onUpdate={() => undefined}
        onDismiss={() => undefined}
      />
      <CodexSessionComposer draft="Add idempotency keys to the payments handler." />
    </ComposerFrame>
  )
})

export const providerUpdating = defineFixture({
  render: () => (
    <ComposerFrame>
      <ProviderUpdatingNotice provider="Codex" version="0.170.0" />
      <CodexSessionComposer draft="Add idempotency keys to the payments handler." disabledReason="Codex is updating" />
    </ComposerFrame>
  )
})

// GEN-48, pending owner review.
const mentionMenu = (state: keyof typeof fileMentionSamples, draft = 'Compare @read') =>
  defineFixture({
    render: () => (
      <ComposerFrame menuRoom>
        <ComposerDemo draft={draft} fileMentions={fileMentionSamples[state]} />
      </ComposerFrame>
    )
  })

export const fileMentions = mentionMenu('ready')
export const fileMentionsEmpty = mentionMenu('ready', 'Compare @missing')
export const fileMentionsLoading = mentionMenu('loading')
export const fileMentionsFailed = mentionMenu('failed')
export const fileMentionsPartial = mentionMenu('partial')
export const fileMentionsUnavailable = mentionMenu('unavailable')

export const withReviewComment = defineFixture({
  render: () => (
    <ComposerFrame>
      <CardComposer
        draft="Check the change"
        onDraftChange={() => undefined}
        comments={[stagedComment]}
        onRemoveComment={() => undefined}
        turn="idle"
        sendMode="send"
        model={<FixedModelPicker />}
        onSend={() => undefined}
        onStop={() => undefined}
      />
    </ComposerFrame>
  )
})

function QuotedDraft() {
  const [draft, setDraft] = useState('Preserve this draft')
  const [quotes, setQuotes] = useState([
    { quote: '18 requests/s', comment: 'Check the peak rate' },
    { quote: '18 requests/s', comment: 'Compare with last week' }
  ])
  return (
    <ComposerFrame menuRoom>
      <CardComposer
        draft={draft}
        onDraftChange={setDraft}
        comments={quotes}
        onEditQuote={(entry, comment) => {
          setQuotes(quotes.map((item) => (item === entry ? { ...item, comment } : item)))
          return true
        }}
        onRemoveComment={(index) => setQuotes(quotes.filter((_, i) => i !== index))}
        turn="idle"
        sendMode="send"
        model={<FixedModelPicker />}
        onSend={() => undefined}
        onStop={() => undefined}
      />
    </ComposerFrame>
  )
}

export const withQuotes = defineFixture({ render: () => <QuotedDraft /> })

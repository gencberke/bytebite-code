import type { ReactNode } from 'react'
import { providers } from '@/components/session-list/session-list-samples'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ComposerDemo } from './composer-demo'
import {
  attachments as sampleAttachments,
  codexModels,
  contextUsage,
  contextUsageCritical,
  multilineDraft,
  queuedMessages
} from './composer-samples'
import { ModelOptionsPicker } from './model-options-picker'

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

export const idleMultilineDraft = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo draft={multilineDraft} usage={contextUsage} />
    </ComposerFrame>
  )
})

export const workingStop = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo turn="working" usage={contextUsage} />
    </ComposerFrame>
  )
})

export const workingQueueAndSteer = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo
        turn="working"
        canSteer
        queued={queuedMessages}
        draft="Use the secondary token for counts."
        usage={contextUsage}
      />
    </ComposerFrame>
  )
})

export const workingQueueWithoutSteer = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo turn="working" queued={queuedMessages.slice(0, 1)} usage={contextUsage} />
    </ComposerFrame>
  )
})

export const stopping = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo turn="stopping" usage={contextUsage} />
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

export const planAndFullAccess = defineFixture({
  render: () => (
    <ComposerFrame>
      <ComposerDemo planning modeId="full" usage={contextUsageCritical} />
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
      <ComposerDemo open="models" usage={contextUsage} />
    </ComposerFrame>
  )
})

export const effortPanelOpen = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo open="effort" usage={contextUsage} />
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
        disabledReason="Set when the session starts."
        onModelChange={() => {}}
        onEffortChange={() => {}}
        onFastChange={() => {}}
        onOptionChange={() => {}}
      />
    </ComposerFrame>
  )
})

export const contextPopoverOpen = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo open="context" usage={contextUsageCritical} />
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

export const slashMenuLoadingSkills = defineFixture({
  render: () => (
    <ComposerFrame menuRoom>
      <ComposerDemo draft="/" loadingSkills />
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

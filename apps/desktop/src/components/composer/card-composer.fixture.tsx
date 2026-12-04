import type { ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { CardComposerDemo } from './card-composer-demo'
import { draftImages, multilineDraft, queuedMessages } from './composer-samples'

// The card composer's own states (GEN-290, owner 2026-12-03), on the chat canvas. The shell around
// it is in app-shell:cardComposer*; New session's headline over it is in new-session:headline*.

function Canvas({ children, menuRoom }: { children: ReactNode; menuRoom?: boolean }) {
  return (
    <ChatFrame>
      {menuRoom ? <div className="h-96" /> : null}
      {children}
    </ChatFrame>
  )
}

/** Empty: two lines' room for the draft, and the foot row with Attach, the work mode and the model. */
export const empty = defineFixture({
  render: () => (
    <Canvas>
      <CardComposerDemo />
    </Canvas>
  )
})

/** A draft of several lines: the card grows, and the foot row stays at its bottom. */
export const longDraft = defineFixture({
  render: () => (
    <Canvas>
      <CardComposerDemo draft={multilineDraft} />
    </Canvas>
  )
})

/** Images and a skill above the draft, on the text's leading edge. */
export const draftWithAttachments = defineFixture({
  render: () => (
    <Canvas>
      <CardComposerDemo
        draft="Compare these three against the composer in the reference."
        attachments={draftImages}
        skills={[{ id: 'code-review', label: 'Code Review' }]}
      />
    </Canvas>
  )
})

/** A working Codex Turn with nothing queued: the card shows Stop, and its draft would queue. */
export const working = defineFixture({
  render: () => (
    <Canvas>
      <CardComposerDemo turn="working" codex />
    </Canvas>
  )
})

/** A working Turn with queued messages above the card, which shows Stop. */
export const workingWithQueue = defineFixture({
  render: () => (
    <Canvas>
      <CardComposerDemo turn="working" canSteer queued={queuedMessages} />
    </Canvas>
  )
})

/** Full access: the mode's own glyph in the warning tone. */
export const fullAccessMode = defineFixture({
  render: () => (
    <Canvas>
      <CardComposerDemo modeId="full" />
    </Canvas>
  )
})

/** The work mode's glyph opens the menu with every mode's name and description. */
export const workModeMenu = defineFixture({
  render: () => (
    <Canvas menuRoom>
      <CardComposerDemo open="modes" />
    </Canvas>
  )
})

/** The model opens its picker from the foot row's start, over the conversation. */
export const modelMenu = defineFixture({
  render: () => (
    <Canvas menuRoom>
      <CardComposerDemo open="models" />
    </Canvas>
  )
})

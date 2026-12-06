import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { CardComposer } from '@/components/composer/card-composer'
import { FixedModelPicker } from '@/components/composer/composer-demo'
import { UserMessage } from '@/components/session-timeline/user-message'
import { AttachmentPicker } from './attachment-picker'
import { AttachmentPreview, AttachmentFeedback, SavedAttachments, EditorAttemptNotice } from './attachment-details'
import { AttachmentIntake } from './attachment-intake'
import { attachmentChoices, documentAttachment, failedAttachment, failedEditor } from './attachment-samples'

const frame = (child: ReactNode) => <div className="w-184 bg-chat-canvas p-6">{child}</div>
export const selection = defineFixture({
  render: () => (
    <AttachmentPicker
      choices={attachmentChoices}
      notice="Mock files. Choose a sample without opening your workspace."
      onSelect={() => {}}
      onClose={() => {}}
    />
  )
})
export const document = defineFixture({
  render: () => <AttachmentPreview view={documentAttachment} onClose={() => {}} />
})
export const failed = defineFixture({
  render: () => <AttachmentPreview view={failedAttachment} onClose={() => {}} onRetry={() => {}} />
})
export const preparing = defineFixture({
  render: () =>
    frame(
      <CardComposer
        model={<FixedModelPicker />}
        draft="Inspect these files"
        turn="idle"
        sendMode="send"
        disabledReason="Wait for attachments to finish preparing."
        onDraftChange={() => {}}
        onSend={() => {}}
        onStop={() => {}}
        onAttach={() => {}}
        onInspectAttachment={() => {}}
        onRemoveAttachment={() => {}}
        attachments={[{ id: 'notes', kind: 'file', name: 'request.pdf', status: 'pending' }]}
        attachmentFeedback={
          <AttachmentFeedback items={[{ ...documentAttachment, status: 'preparing' }]} onRetry={() => {}} />
        }
      />
    )
})
export const saved = defineFixture({
  render: () =>
    frame(
      <UserMessage
        message={{ text: 'Review this brief.', timeLabel: '10:42', delivery: 'sent' }}
        attachments={<SavedAttachments items={[{ ...documentAttachment, saved: true }]} onInspect={() => {}} />}
      />
    )
})
export const drop = defineFixture({
  render: () =>
    frame(
      <AttachmentIntake preview onFiles={() => {}}>
        <CardComposer
          model={<FixedModelPicker />}
          draft=""
          turn="idle"
          sendMode="send"
          onDraftChange={() => {}}
          onSend={() => {}}
          onStop={() => {}}
        />
      </AttachmentIntake>
    )
})
export const editorFailed = defineFixture({
  render: () => frame(<EditorAttemptNotice view={failedEditor} onRetry={() => {}} />)
})

// Pending native comparison states for GEN-24; the earlier mock fixture stays available.
const positionedTarget = 'specs/field notes:phase#draft.txt:7:3'
export const editorMissingFile = defineFixture({
  render: () =>
    frame(
      <EditorAttemptNotice
        view={{
          status: 'error',
          target: positionedTarget,
          error: 'Could not find or access the referenced file: No such file or directory (os error 2)'
        }}
        onRetry={() => {}}
      />
    )
})
export const editorSystemPosition = defineFixture({
  render: () =>
    frame(
      <EditorAttemptNotice
        view={{
          status: 'success',
          target: positionedTarget,
          notice:
            'The system text editor was asked to open the file. macOS cannot pass it a line or column from this link.'
        }}
        onRetry={() => {}}
      />
    )
})

// Pending GEN-23 native comparison. The mock document preview keeps its existing fixture.
export const imagePreview = defineFixture({
  render: () => (
    <AttachmentPreview
      view={{
        id: 'reference',
        name: 'reference.png',
        kind: 'image',
        typeLabel: 'image/png',
        sizeLabel: '194 B',
        originLabel: 'Dropped file',
        status: 'ready',
        previewUrl:
          'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAGAAAABACAIAAABqVuVZAAAAiUlEQVR4nO3QMQ2AQADAwLeEFFZmRkSgAEkYwgQOnpEOl1RAc2NZT00avx/EAwQIECBA4QABAgQIUDhAgAABAhQOECBAgACFG8+9axIgQIAAAQoHCBAgQIDCAQIECBCgcIAAAQIEKBygL6DtOjQJECBAgACFAwQIECBA4QABAgQIUDhAgAAB+rMXbPQzzpETn4EAAAAASUVORK5CYII='
      }}
      onClose={() => {}}
    />
  )
})

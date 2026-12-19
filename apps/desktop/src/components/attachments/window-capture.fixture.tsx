import { useState } from 'react'
import { CardComposer } from '@/components/composer/card-composer'
import { FixedModelPicker } from '@/components/composer/composer-demo'
import { Button } from '@/components/ui/button'
import { defineFixture } from '@/fixtures/define-fixture'
import { WindowCapture } from './window-capture'
import { chartWindow, otherSession } from './window-capture-samples'
import type { DraftWindowCapture, WindowCaptureView } from './window-capture-view'

/** Pending GEN-83 comparison. All actions stay in this sample, including removal. */
function CaptureDemo({
  view = chartWindow,
  switched = false,
  showText = false,
  initialDraft
}: {
  view?: WindowCaptureView
  switched?: boolean
  showText?: boolean
  initialDraft?: DraftWindowCapture
}) {
  const current = switched ? otherSession : view.session
  const [capture, setCapture] = useState(initialDraft)
  const [reviewing, setReviewing] = useState(!initialDraft)
  const [inspecting, setInspecting] = useState(false)
  const [draft, setDraft] = useState(switched ? '' : 'What could explain the difference at 100 files?')
  const remove = () => {
    setCapture(undefined)
    setInspecting(false)
  }

  return (
    <div className="flex w-184 max-w-full flex-col gap-3 bg-chat-canvas p-6">
      <div className="flex items-center justify-between gap-3 text-row">
        <span className="font-medium">{current.title}</span>
        {!capture && (
          <Button size="sm" variant="outline" onClick={() => setReviewing(true)}>
            Review sample capture
          </Button>
        )}
      </div>
      <CardComposer
        model={<FixedModelPicker />}
        draft={draft}
        onDraftChange={setDraft}
        turn="idle"
        sendMode="send"
        disabledReason="Sending is disabled in this preview."
        onSend={() => {}}
        onStop={() => {}}
        attachments={
          capture
            ? [{ id: capture.id, kind: 'image', name: capture.title, previewUrl: capture.imageUrl, status: 'ready' }]
            : []
        }
        attachmentFeedback={
          capture && (
            <p role="status" className="px-1 py-1 text-xs text-muted-foreground">
              {capture.app} · {capture.title} · {capture.timeLabel} ·{' '}
              {capture.appText ? 'Image and app text' : 'App text excluded'}
            </p>
          )
        }
        onInspectAttachment={() => setInspecting(true)}
        onRemoveAttachment={remove}
      />
      {reviewing && (
        <WindowCapture
          view={view}
          currentSession={current}
          showTextInitially={showText}
          onDiscard={() => setReviewing(false)}
          onAdd={(value) => {
            if (value.session.id !== current.id) return
            setCapture(value)
            setReviewing(false)
          }}
        />
      )}
      {inspecting && capture && <WindowCapture view={capture} onClose={() => setInspecting(false)} />}
    </div>
  )
}

export const review = defineFixture({ render: () => <CaptureDemo /> })
export const inspectText = defineFixture({ render: () => <CaptureDemo showText /> })
export const textTruncated = defineFixture({
  render: () => <CaptureDemo showText view={{ ...chartWindow, appTextTruncated: true }} />
})
export const textUnavailable = defineFixture({
  render: () => <CaptureDemo view={{ ...chartWindow, appText: undefined }} />
})
export const windowUnavailable = defineFixture({
  render: () => <CaptureDemo view={{ ...chartWindow, imageUrl: undefined, appText: undefined }} />
})
export const sessionChanged = defineFixture({ render: () => <CaptureDemo switched /> })
export const inDraft = defineFixture({
  render: () => <CaptureDemo initialDraft={{ ...chartWindow, appText: undefined }} />
})
export const inDraftWithText = defineFixture({ render: () => <CaptureDemo initialDraft={chartWindow} /> })

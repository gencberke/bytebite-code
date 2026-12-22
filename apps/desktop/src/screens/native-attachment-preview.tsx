import { useEffect, useState } from 'react'
import type { AttachmentPreviewTarget, AttachmentSample, NativeAttachmentSource } from '@/app-source/attachment-source'
import { AttachmentContent, AttachmentPreview } from '@/components/attachments/attachment-details'
import type { AttachmentDetailView } from '@/components/attachments/attachment-view'
import { previewRetryLabel } from '@/components/attachments/attachment-wording'

export function NativeAttachmentPreview({
  source,
  target,
  detail,
  onClose,
  onRetry
}: {
  source: NativeAttachmentSource
  target: AttachmentPreviewTarget
  detail: AttachmentDetailView
  /** The conversation gallery owns dismissal when embedding the preview. */
  onClose?: () => void
  onRetry?: () => void
}) {
  const [attempt, setAttempt] = useState(0)
  const [result, setResult] = useState<{
    target: AttachmentPreviewTarget
    attempt: number
    sample?: AttachmentSample
    error?: string
  }>()
  useEffect(() => {
    if (detail.status !== 'ready') return
    let active = true
    void source.preview(target).then(
      (sample) => {
        if (active) setResult({ target, attempt, sample })
      },
      (error: unknown) => {
        if (active) setResult({ target, attempt, error: String(error) })
      }
    )
    return () => {
      active = false
    }
  }, [attempt, detail.status, source, target])

  const current = result?.target === target && result.attempt === attempt ? result : undefined
  const view: AttachmentDetailView = current?.sample
    ? { ...detail, previewUrl: current.sample.imageDataUrl, text: current.sample.text }
    : current?.error
      ? { ...detail, status: 'error', error: current.error }
      : { ...detail, status: 'preparing' }
  const props =
    detail.status !== 'ready'
      ? { view: detail, onRetry }
      : {
          view,
          onRetry: () => setAttempt((value) => value + 1),
          retryLabel: previewRetryLabel
        }
  return onClose ? <AttachmentPreview {...props} onClose={onClose} /> : <AttachmentContent {...props} />
}

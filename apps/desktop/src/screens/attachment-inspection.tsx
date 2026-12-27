import { useCallback, useEffect, useState, useSyncExternalStore } from 'react'
import { attachmentTargetKey } from '@/app-source/attachment-source'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { SessionController } from '@/app/session-controller'
import { SavedAttachments } from '@/components/attachments/attachment-details'
import type { HistoryItem } from '@/generated/contracts'
import { attachmentDetail, durableAttachmentDetail } from './attachment-mapping'
import { NativeAttachmentPreview } from './native-attachment-preview'
import type { AttachmentDetailView } from '@/components/attachments/attachment-view'

type Inspection = AttachmentPreviewTarget & { detail?: AttachmentDetailView; inheritedBy?: string }

/**
 * The attachment the reader inspects in a native preview: a draft, queued or sent message's.
 * Inspection ends when the composer's attachment target changes or Settings opens or closes.
 */
export function useAttachmentInspection(controller: SessionController, settingsOpen: boolean, selected?: string) {
  const [nativeInspection, setNativeInspection] = useState<Inspection>()
  const native = controller.composer.native
  const attachmentKey = attachmentTargetKey(controller.attachmentTarget)
  useEffect(() => {
    setNativeInspection(undefined)
  }, [controller, attachmentKey, settingsOpen, selected])
  const closeNativeInspection = useCallback(() => setNativeInspection(undefined), [])
  const savedMessageAttachments = useCallback(
    (message: HistoryItem, inheritedFrom?: string) => {
      const items = message.attachments?.map((item) => durableAttachmentDetail(item, 'message'))
      // UserMessage suppresses an empty text bubble when given an attachment slot.
      if (!items?.length) return <></>
      const target = { kind: 'message' as const, sessionId: message.sessionId, itemId: message.id }
      return (
        <SavedAttachments
          items={items}
          renderImage={
            native
              ? (detail) => (
                  <NativeAttachmentPreview
                    key={detail.id}
                    source={native}
                    target={{ ...target, attachmentId: detail.id }}
                    detail={detail}
                  />
                )
              : undefined
          }
          onThumbnail={(attachmentId, show) => native?.messageThumbnail({ ...target, attachmentId }, show)}
          onInspect={(attachmentId) => {
            const detail = items.find((item) => item.id === attachmentId)
            // Only the recursive source reader supplies the verified ancestor id.
            const inheritedBy = inheritedFrom === message.sessionId ? selected : undefined
            if (detail) setNativeInspection({ ...target, attachmentId, detail, inheritedBy })
          }}
        />
      )
    },
    [native, selected]
  )
  return {
    target: nativeInspection,
    attachmentKey,
    inspect: setNativeInspection,
    close: closeNativeInspection,
    savedMessageAttachments
  }
}

/** Keep the preview independent of which message rows are mounted. */
export function InspectedAttachment({
  controller,
  target,
  attachmentKey,
  selected,
  onClose
}: {
  controller: SessionController
  target: Inspection
  attachmentKey: string
  selected?: string
  onClose: () => void
}) {
  useSyncExternalStore(controller.composer.subscribe, controller.composer.read)
  const composer = useSyncExternalStore(controller.composerView.subscribe, controller.composerView.read)
  const archived = composer.session?.archive || composer.block?.kind === 'archived'
  const store = controller.selectedSession
  const work = useSyncExternalStore(store.subscribe, () => store.read().work)
  const native = controller.composer.native!
  const attached = controller.draftAttachments
  const inspectedDraft =
    target.kind === 'draft' && attachmentTargetKey(target.target) === attachmentKey
      ? attached.find((item) => item.id === target.attachmentId)
      : undefined
  const inspectedQueue =
    target.kind === 'queue' && selected === target.sessionId
      ? work?.queue
          .find((item) => item.id === target.queuedMessageId)
          ?.attachments?.find((item) => item.id === target.attachmentId)
      : undefined
  if (
    target.kind === 'message' &&
    selected &&
    (target.sessionId === selected || target.inheritedBy === selected) &&
    target.detail
  ) {
    return <NativeAttachmentPreview source={native} target={target} detail={target.detail} onClose={onClose} />
  }
  return inspectedDraft || inspectedQueue ? (
    <NativeAttachmentPreview
      source={native}
      target={target}
      detail={inspectedDraft ? attachmentDetail(inspectedDraft) : durableAttachmentDetail(inspectedQueue!, 'queue')}
      onClose={onClose}
      onRetry={inspectedDraft && !archived ? () => controller.retryAttachment(inspectedDraft.id) : undefined}
    />
  ) : null
}

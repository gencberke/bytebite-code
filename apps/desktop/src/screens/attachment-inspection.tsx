import { useCallback, useEffect, useState, useSyncExternalStore } from 'react'
import { attachmentTargetKey } from '@/app-source/attachment-source'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { SessionController } from '@/app/session-controller'
import { SavedAttachments } from '@/components/attachments/attachment-details'
import type { HistoryItem } from '@/generated/contracts'
import { attachmentDetail, durableAttachmentDetail } from './attachment-mapping'
import { NativeAttachmentPreview } from './native-attachment-preview'

/**
 * The attachment the reader inspects in a native preview: a draft, queued or sent message's.
 * Inspection ends when the composer's attachment target changes or Settings opens or closes.
 */
export function useAttachmentInspection(
  controller: SessionController,
  selected: string | undefined,
  settingsOpen: boolean
) {
  const [nativeInspection, setNativeInspection] = useState<AttachmentPreviewTarget>()
  const native = controller.composer.native
  const attachmentKey = attachmentTargetKey(controller.attachmentTarget)
  useEffect(() => {
    setNativeInspection(undefined)
  }, [attachmentKey, settingsOpen])
  const closeNativeInspection = useCallback(() => setNativeInspection(undefined), [])
  const savedMessageAttachments = useCallback(
    (message: HistoryItem) =>
      message.attachments?.length ? (
        <>
          <SavedAttachments
            items={message.attachments.map((item) => durableAttachmentDetail(item, 'message'))}
            onThumbnail={(attachmentId, show) =>
              native?.messageThumbnail(
                { kind: 'message', sessionId: message.sessionId, itemId: message.id, attachmentId },
                show
              )
            }
            onInspect={(attachmentId) =>
              setNativeInspection({
                kind: 'message',
                sessionId: message.sessionId,
                itemId: message.id,
                attachmentId
              })
            }
          />
          {native &&
          nativeInspection?.kind === 'message' &&
          nativeInspection.sessionId === selected &&
          nativeInspection.itemId === message.id
            ? message.attachments
                .filter((item) => item.id === nativeInspection.attachmentId)
                .map((item) => (
                  <NativeAttachmentPreview
                    key={item.id}
                    source={native}
                    target={nativeInspection}
                    detail={durableAttachmentDetail(item, 'message')}
                    onClose={closeNativeInspection}
                  />
                ))
            : null}
        </>
      ) : (
        // An element, though empty: UserMessage hides an empty text bubble only when it is given attachments.
        <></>
      ),
    [native, nativeInspection, selected, closeNativeInspection]
  )
  return {
    target: nativeInspection,
    attachmentKey,
    inspect: setNativeInspection,
    close: closeNativeInspection,
    savedMessageAttachments
  }
}

/** The native preview of a draft or queued attachment the reader inspects. */
export function InspectedAttachment({
  controller,
  target,
  attachmentKey,
  selected,
  onClose
}: {
  controller: SessionController
  target: AttachmentPreviewTarget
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

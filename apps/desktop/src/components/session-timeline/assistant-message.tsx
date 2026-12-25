import type { ReactNode } from 'react'
import { ChatMarkdown } from './chat-markdown'
import { CopyButton } from './copy-button'
import type { AssistantMessageView } from './timeline-view'
import { usePacedText } from './use-paced-text'

type AssistantMessageProps = {
  message: AssistantMessageView
  /** Copy and time appear only under the last reply of a settled turn. */
  showControls?: boolean
  enhance?: boolean
  /** The reply is still arriving: reveal it at a steady pace. */
  streaming?: boolean
  /** Keep the words already revealed while a replacement is still unavailable. */
  holdText?: boolean
  /**
   * Pending (GEN-67): further actions after Copy and the time, such as Fork from this response.
   * They may reveal themselves on hover and focus through the `group/reply` the reply carries.
   */
  actions?: ReactNode
  /** Pending (GEN-67): a reply inherited from a fork's source keeps its time and offers no actions, Copy included. */
  inherited?: boolean
}

/** The agent's reply: unboxed prose across the column. */
export function AssistantMessage({
  message,
  showControls,
  enhance = true,
  streaming = false,
  holdText = false,
  actions,
  inherited = false
}: AssistantMessageProps) {
  const { text, coveredSource } = usePacedText(message.text, streaming, holdText)
  return (
    <div
      data-slot="assistant-message"
      data-quotable={(showControls && !inherited && !streaming) || undefined}
      data-reply-pacing={text !== message.text || undefined}
      className="group/reply flex flex-col gap-1"
    >
      <ChatMarkdown
        text={text}
        workspaceImages
        enhance={enhance && !holdText && !inherited}
        streaming={streaming}
        coveredSource={coveredSource}
        className="text-reading text-chat-foreground"
      />
      {showControls && !streaming && (
        <div className="-ml-1 flex select-none items-center gap-1 text-xs text-chat-foreground-faint">
          {inherited ? null : <CopyButton text={message.text} label="Copy reply" />}
          <span className={inherited ? 'pl-1 tabular-nums' : 'tabular-nums'}>{message.timeLabel}</span>
          {inherited ? null : actions}
        </div>
      )}
    </div>
  )
}

import { ChatMarkdown } from './chat-markdown'
import { CopyButton } from './copy-button'
import type { AssistantMessageView } from './timeline-view'
import { usePacedText } from './use-paced-text'

type AssistantMessageProps = {
  message: AssistantMessageView
  /** Copy and time appear only under the last reply of a settled turn. */
  showControls?: boolean
  /** The reply is still arriving: reveal it at a steady pace. */
  streaming?: boolean
}

/** The agent's reply: unboxed prose across the column. */
export function AssistantMessage({ message, showControls, streaming = false }: AssistantMessageProps) {
  const { text, coveredSource } = usePacedText(message.text, streaming)
  return (
    <div data-slot="assistant-message" className="flex flex-col gap-1">
      <ChatMarkdown
        text={text}
        workspaceImages
        streaming={streaming}
        coveredSource={coveredSource}
        className="text-reading text-chat-foreground"
      />
      {showControls && !streaming && (
        <div className="-ml-1 flex items-center gap-1 text-xs text-chat-foreground-faint">
          <CopyButton text={message.text} label="Copy reply" />
          <span className="tabular-nums">{message.timeLabel}</span>
        </div>
      )}
    </div>
  )
}

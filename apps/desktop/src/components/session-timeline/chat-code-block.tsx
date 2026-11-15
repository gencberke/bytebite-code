import { BlockHeader } from './block-header'
import { CopyButton } from './copy-button'

/** A fenced code block in a message. Syntax highlighting is not added yet. */
export function ChatCodeBlock({ code, language }: { code: string; language?: string }) {
  return (
    <div data-slot="chat-code-block" className="surface-inset group/code relative my-3 overflow-hidden">
      {language ? (
        <BlockHeader actions={<CopyButton text={code} label="Copy code" />}>{language}</BlockHeader>
      ) : (
        <CopyButton
          text={code}
          label="Copy code"
          className="absolute top-1 right-1 opacity-0 group-focus-within/code:opacity-100 group-hover/code:opacity-100"
        />
      )}
      <pre className="overflow-x-auto px-3 py-2.5 font-mono text-chat-code text-chat-code-foreground">
        <code>{code}</code>
      </pre>
    </div>
  )
}

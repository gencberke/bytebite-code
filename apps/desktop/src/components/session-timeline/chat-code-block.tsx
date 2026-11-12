import { CopyButton } from './copy-button'

/** A fenced code block in a message. Syntax highlighting is not added yet. */
export function ChatCodeBlock({ code, language }: { code: string; language?: string }) {
  return (
    <div
      data-slot="chat-code-block"
      className="group/code relative my-3 overflow-hidden rounded-lg border border-chat-code-border bg-chat-code-surface"
    >
      {language ? (
        <div className="flex h-7.5 items-center justify-between pr-1 pl-3.5">
          <span className="text-xs text-chat-foreground-faint">{language}</span>
          <CopyButton text={code} label="Copy code" />
        </div>
      ) : (
        <CopyButton
          text={code}
          label="Copy code"
          className="absolute top-1 right-1 opacity-0 group-focus-within/code:opacity-100 group-hover/code:opacity-100"
        />
      )}
      <pre
        className={
          language
            ? 'overflow-x-auto px-3.5 pb-3 font-mono text-chat-code text-chat-code-foreground'
            : 'overflow-x-auto px-3.5 py-3 font-mono text-chat-code text-chat-code-foreground'
        }
      >
        <code>{code}</code>
      </pre>
    </div>
  )
}

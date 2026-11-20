import type { ReactNode } from 'react'

/** Renders fixture content on the chat canvas, in the prose column. */
export function ChatFrame({ children }: { children: ReactNode }) {
  return (
    <div className="w-180 bg-chat-canvas px-4 py-6 text-chat-foreground">
      <div className="mx-auto flex w-full max-w-(--chat-content-max-width) flex-col gap-6">{children}</div>
    </div>
  )
}

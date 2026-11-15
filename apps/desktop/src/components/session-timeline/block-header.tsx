import type { ReactNode } from 'react'

/**
 * The label row of a block set into the conversation (main.css, `surface-inset`): what the
 * block is, then its actions. Plans and code blocks share it, so their heads line up.
 */
export function BlockHeader({ icon, children, actions }: { icon?: ReactNode; children: ReactNode; actions?: ReactNode }) {
  return (
    <header className="flex h-control-md shrink-0 items-center gap-2 border-b border-chat-code-border pr-1 pl-3 text-xs text-chat-foreground-faint [&_svg]:shrink-0">
      {icon}
      <span className="min-w-0 flex-1 truncate font-medium">{children}</span>
      {actions}
    </header>
  )
}

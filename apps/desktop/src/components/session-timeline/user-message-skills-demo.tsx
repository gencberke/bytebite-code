// Fixture support for the pending ways a sent message shows its Skills (GEN-75), kept out of the
// product `UserMessage`: B writes them as a mono `/name` before the text, C names them in a
// caption under the message.
import { ChatMarkdown } from './chat-markdown'

export function SentSkillsVariant({ text, skills, variant }: { text: string; skills: string[]; variant: 'b' | 'c' }) {
  return (
    <div className="flex flex-col items-end gap-1">
      {variant === 'b' || text ? (
        <div className="max-w-4/5 rounded-xl bg-chat-user-surface px-3 py-2 text-reading text-chat-foreground-strong">
          {variant === 'b' ? (
            <p className="font-mono text-chat-code text-chat-foreground-faint">
              {skills.map((name) => `/${name}`).join(' ')}
            </p>
          ) : null}
          <ChatMarkdown text={text} />
        </div>
      ) : null}
      {variant === 'c' ? (
        <span className="max-w-4/5 text-right text-xs text-chat-foreground-faint">Skills: {skills.join(', ')}</span>
      ) : null}
      <span className="text-xs text-chat-foreground-faint tabular-nums">3:53 PM</span>
    </div>
  )
}

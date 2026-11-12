import { shortcuts, type ShortcutId } from '@/lib/shortcuts'
import { ShortcutHint } from './shortcut-hint'

/** Shortcuts as a two-column list: what it does, then the keys. */
export function ShortcutList({ ids }: { ids: ShortcutId[] }) {
  return (
    <dl data-slot="shortcut-list" className="grid grid-cols-[1fr_auto] gap-x-8 gap-y-1.5 text-xs">
      {ids.map((id) => (
        <div key={id} className="contents">
          <dt className="text-left text-chat-foreground-faint">{shortcuts[id].title}</dt>
          <dd className="text-right text-chat-foreground">
            <ShortcutHint id={id} className="opacity-100" />
          </dd>
        </div>
      ))}
    </dl>
  )
}

import { Kbd } from '@/components/ui/kbd'
import { shortcutKeys, shortcutLabel, shortcuts, type ShortcutId } from '@/lib/shortcuts'

/** Shortcuts as a two-column list: what it does, then the keys as keycaps. */
export function ShortcutList({ ids }: { ids: ShortcutId[] }) {
  return (
    <dl data-slot="shortcut-list" className="grid grid-cols-[1fr_auto] items-center gap-x-8 gap-y-1.5 text-xs">
      {ids.map((id) => (
        <div key={id} className="contents">
          <dt className="text-left text-chat-foreground-faint">{shortcuts[id].title}</dt>
          <dd className="flex justify-end gap-1">
            <span className="sr-only">{shortcutLabel(id)}</span>
            {shortcutKeys(id).map((key) => (
              <Kbd key={key} aria-hidden="true">
                {key}
              </Kbd>
            ))}
          </dd>
        </div>
      ))}
    </dl>
  )
}

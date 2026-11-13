import { Package, SquareSlash } from 'lucide-react'
import { useEffect, useRef } from 'react'
import { cn } from '@/lib/class-names'
import type { SlashItemView, SlashMenuView } from './composer-view'

/** The items a `/query` shows: commands first, then skills, each matching token or label. */
export function filterSlashItems(menu: SlashMenuView, query: string): SlashItemView[] {
  const needle = query.toLowerCase()
  const matches = menu.items.filter(
    (item) => item.token.slice(1).toLowerCase().includes(needle) || item.label.toLowerCase().includes(needle)
  )
  return [...matches.filter((item) => item.kind === 'command'), ...matches.filter((item) => item.kind === 'skill')]
}

type SlashMenuProps = {
  id: string
  items: SlashItemView[]
  loadingSkills?: boolean
  activeIndex: number
  onActiveIndexChange: (index: number) => void
  onChoose: (item: SlashItemView) => void
}

/**
 * The list above the composer while the draft is `/query`. The textarea keeps focus and
 * drives it with the arrow keys, Enter or Tab, and Esc (`Composer`).
 */
export function SlashMenu({ id, items, loadingSkills, activeIndex, onActiveIndexChange, onChoose }: SlashMenuProps) {
  const list = useRef<HTMLDivElement>(null)

  useEffect(() => {
    list.current?.querySelector(`#${CSS.escape(optionId(id, activeIndex))}`)?.scrollIntoView({ block: 'nearest' })
  }, [id, activeIndex])

  const commandCount = items.filter((item) => item.kind === 'command').length

  return (
    <div
      ref={list}
      id={id}
      role="listbox"
      aria-label="Commands and skills"
      data-slot="slash-menu"
      className="absolute inset-x-0 bottom-full mb-2 max-h-72 overflow-y-auto rounded-lg border bg-popover p-1 text-popover-foreground shadow-floating"
    >
      {items.length === 0 && !loadingSkills ? (
        <p className="px-2 py-1.5 text-xs text-muted-foreground">No command or skill matches.</p>
      ) : null}
      {items.map((item, index) => (
        <div key={item.id} role="presentation">
          {index === 0 && item.kind === 'command' ? <GroupHeading>Commands</GroupHeading> : null}
          {index === commandCount && item.kind === 'skill' ? <GroupHeading>Skills</GroupHeading> : null}
          <SlashOption
            id={optionId(id, index)}
            item={item}
            active={index === activeIndex}
            onHover={() => onActiveIndexChange(index)}
            onChoose={() => onChoose(item)}
          />
        </div>
      ))}
      {loadingSkills ? <p className="px-2 py-1.5 text-xs text-muted-foreground">Loading skills…</p> : null}
    </div>
  )
}

export const optionId = (menuId: string, index: number) => `${menuId}-option-${index}`

function GroupHeading({ children }: { children: string }) {
  return <p className="px-2 pt-1.5 pb-1 text-2xs font-medium text-muted-foreground">{children}</p>
}

function SlashOption({
  id,
  item,
  active,
  onHover,
  onChoose
}: {
  id: string
  item: SlashItemView
  active: boolean
  onHover: () => void
  onChoose: () => void
}) {
  const Icon = item.kind === 'skill' ? Package : SquareSlash
  return (
    <div
      id={id}
      role="option"
      aria-selected={active}
      // Keep focus in the textarea.
      onMouseDown={(event) => event.preventDefault()}
      onMouseMove={active ? undefined : onHover}
      onClick={onChoose}
      className={cn(
        'flex cursor-default items-start gap-2 rounded-sm px-2 py-1.5',
        active && 'bg-accent text-accent-foreground'
      )}
    >
      <Icon className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
      <span className="min-w-0 flex-1">
        <span className="block truncate font-mono text-chat-code font-medium">{item.token}</span>
        {item.description ? (
          <span className="block truncate text-xs text-muted-foreground">{item.description}</span>
        ) : null}
      </span>
      {item.scope ? <span className="shrink-0 pt-0.5 text-2xs text-muted-foreground">{item.scope}</span> : null}
    </div>
  )
}

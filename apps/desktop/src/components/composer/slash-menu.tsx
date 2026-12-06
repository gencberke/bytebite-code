import { ArrowRotateCwIcon, CodeSquareSlashIcon, ToolsSkillsIcon } from '@/components/ui/icons'
import { Fragment, useEffect, useRef } from 'react'
import { cn } from '@/lib/class-names'
import type { SlashItemView } from './composer-view'

/**
 * The items a `/query` shows: commands first (only at the draft start), then Skills. In each,
 * names that start with the query come before names and labels that contain it, in list order.
 */
export function filterSlashItems(items: SlashItemView[], query: string, commands = true): SlashItemView[] {
  const needle = query.toLowerCase()
  const starts: SlashItemView[][] = [[], []]
  const contains: SlashItemView[][] = [[], []]
  for (const item of items) {
    if (item.kind === 'command' && !commands) continue
    const group = item.kind === 'command' ? 0 : 1
    const name = item.token.slice(1).toLowerCase()
    if (name.startsWith(needle)) starts[group]!.push(item)
    else if (name.includes(needle) || item.label.toLowerCase().includes(needle)) contains[group]!.push(item)
  }
  return [...starts[0]!, ...contains[0]!, ...starts[1]!, ...contains[1]!]
}

type SlashMenuProps = {
  id: string
  items: SlashItemView[]
  /** One muted line under the rows. */
  status?: string
  /** Offered as the last row; it is an option the keys reach like the others. */
  retry?: boolean
  activeIndex: number
  onActiveIndexChange: (index: number) => void
  onChoose: (item: SlashItemView) => void
  onRetry?: () => void
}

/**
 * The list above the composer while the caret ends a `/query`. The textarea keeps focus and
 * drives it with the arrow keys, Enter or Tab, and Esc (`Composer`).
 */
export function SlashMenu({
  id,
  items,
  status,
  retry,
  activeIndex,
  onActiveIndexChange,
  onChoose,
  onRetry
}: SlashMenuProps) {
  const list = useRef<HTMLDivElement>(null)

  useEffect(() => {
    list.current?.querySelector(`#${CSS.escape(optionId(id, activeIndex))}`)?.scrollIntoView({ block: 'nearest' })
  }, [id, activeIndex])

  const hinted = items[activeIndex]

  return (
    <div
      data-slot="slash-menu"
      className="surface-floating absolute inset-x-0 bottom-full mb-2 flex flex-col overflow-hidden"
    >
      <div ref={list} id={id} role="listbox" aria-label="Commands and skills" className="max-h-72 min-h-0 overflow-y-auto p-1">
        {items.map((item, index) => {
          const title = slashHeading(items, index)
          return (
            <Fragment key={item.id}>
              {title ? (
                <p role="presentation" className="menu-label flex items-center justify-between gap-2">
                  {title}
                </p>
              ) : null}
              <SlashOption
                id={optionId(id, index)}
                item={item}
                active={index === activeIndex}
                onHover={() => onActiveIndexChange(index)}
                onChoose={() => onChoose(item)}
              />
            </Fragment>
          )
        })}
        {status ? (
          <p role="presentation" className="px-2 py-1.5 text-xs text-muted-foreground">
            {status}
          </p>
        ) : null}
        {retry ? (
          <div
            id={optionId(id, items.length)}
            role="option"
            aria-selected={activeIndex === items.length}
            data-selected={activeIndex === items.length}
            onMouseDown={(event) => event.preventDefault()}
            onMouseMove={activeIndex === items.length ? undefined : () => onActiveIndexChange(items.length)}
            onClick={onRetry}
            className="menu-item"
          >
            <ArrowRotateCwIcon className="size-3.5" aria-hidden="true" />
            Retry
          </div>
        ) : null}
      </div>
      {hinted?.hint ? (
        <p
          data-slot="slash-menu-hint"
          className="truncate border-t border-border px-3 py-1.5 font-mono text-xs text-muted-foreground"
        >
          {hinted.token} {hinted.hint}
        </p>
      ) : null}
    </div>
  )
}

export const optionId = (menuId: string, index: number) => `${menuId}-option-${index}`

/** The heading a row starts: Commands before the first command, Skills before the first Skill. */
export function slashHeading(items: SlashItemView[], index: number) {
  const item = items[index]
  const previous = items[index - 1]
  if (!item) return undefined
  if (item.kind === 'command') return index === 0 ? 'Commands' : undefined
  return previous?.kind === 'skill' ? undefined : 'Skills'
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
  const Icon = item.kind === 'skill' ? ToolsSkillsIcon : CodeSquareSlashIcon
  return (
    <div
      id={id}
      role="option"
      aria-selected={active}
      data-selected={active}
      // Keep focus in the textarea.
      onMouseDown={(event) => event.preventDefault()}
      onMouseMove={active ? undefined : onHover}
      onClick={onChoose}
      className={cn('menu-item items-start', item.description && 'py-1.5')}
    >
      <Icon className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
      <span className="min-w-0 flex-1">
        <span className="block truncate font-mono text-chat-code font-medium">{item.token}</span>
        {item.description ? (
          <span className="block truncate text-xs text-muted-foreground">{item.description}</span>
        ) : null}
      </span>
      {item.scope ? <span className="shrink-0 pt-0.5 text-xs text-muted-foreground">{item.scope}</span> : null}
    </div>
  )
}

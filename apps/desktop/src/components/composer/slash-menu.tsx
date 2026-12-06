import {
  ArrowRotateCwIcon,
  CodeSquareSlashIcon,
  FolderIcon,
  PluginIcon,
  ToolsSkillsIcon,
  UserIcon
} from '@/components/ui/icons'
import { Fragment, useEffect, useRef } from 'react'
import { cn } from '@/lib/class-names'
import type { SlashItemView, SlashMenuDesign } from './composer-view'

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
  design?: SlashMenuDesign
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
  onRetry,
  design = {}
}: SlashMenuProps) {
  const list = useRef<HTMLDivElement>(null)

  useEffect(() => {
    list.current?.querySelector(`#${CSS.escape(optionId(id, activeIndex))}`)?.scrollIntoView({ block: 'nearest' })
  }, [id, activeIndex])

  const hinted = items[activeIndex]
  const loadingRows = design.states === 'b' && status !== undefined && items.length === 0 && !retry
  const heading = (item: SlashItemView, index: number) => {
    const previous = items[index - 1]
    if (design.sections === 'c') return undefined
    if (item.kind === 'command') return index === 0 ? 'Commands' : undefined
    if (design.sections === 'b') {
      const source = item.scope ?? 'Skills'
      return previous?.kind === 'skill' && (previous.scope ?? 'Skills') === source ? undefined : source
    }
    return previous?.kind === 'skill' ? undefined : 'Skills'
  }

  return (
    <div
      data-slot="slash-menu"
      className="surface-floating absolute inset-x-0 bottom-full mb-2 flex flex-col overflow-hidden"
    >
      <div ref={list} id={id} role="listbox" aria-label="Commands and skills" className="max-h-72 min-h-0 overflow-y-auto p-1">
        {items.map((item, index) => {
          const title = heading(item, index)
          return (
            <Fragment key={item.id}>
              {title ? (
                <p role="presentation" className="menu-label flex items-center justify-between gap-2">
                  {title}
                  {design.states === 'c' && status && index === 0 ? <span className="font-normal">{status}</span> : null}
                </p>
              ) : null}
              <SlashOption
                id={optionId(id, index)}
                item={item}
                row={design.row}
                active={index === activeIndex}
                onHover={() => onActiveIndexChange(index)}
                onChoose={() => onChoose(item)}
              />
            </Fragment>
          )
        })}
        {loadingRows ? (
          <div role="presentation" aria-label={status} className="flex flex-col gap-1 p-1">
            {[0, 1, 2].map((row) => (
              <div key={row} className="flex min-h-control-lg flex-col justify-center gap-1.5 px-1">
                <span className="h-2 w-24 rounded-xs bg-accent" />
                <span className="h-2 w-48 rounded-xs bg-accent-pressed" />
              </div>
            ))}
          </div>
        ) : status && !(design.states === 'c' && items.length > 0) ? (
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
      {hinted?.hint && design.row !== 'c' ? (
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

function SourceIcon({ scope }: { scope: string }) {
  const Icon = scope === 'Project' ? FolderIcon : scope === 'User' ? UserIcon : PluginIcon
  return (
    <span title={scope} className="shrink-0 pt-0.5">
      <Icon className="size-3.5 text-muted-foreground" aria-label={scope} />
    </span>
  )
}

function SlashOption({
  id,
  item,
  row,
  active,
  onHover,
  onChoose
}: {
  id: string
  item: SlashItemView
  row?: 'b' | 'c'
  active: boolean
  onHover: () => void
  onChoose: () => void
}) {
  const Icon = item.kind === 'skill' ? ToolsSkillsIcon : CodeSquareSlashIcon
  const second = row === 'c' ? (item.hint ?? item.description) : item.description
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
      className={cn('menu-item', row === 'b' ? 'items-center' : 'items-start', row !== 'b' && second && 'py-1.5')}
    >
      <Icon className={cn('size-3.5 shrink-0 text-muted-foreground', row !== 'b' && 'mt-0.5')} aria-hidden="true" />
      {row === 'b' ? (
        <span className="flex min-w-0 flex-1 items-baseline gap-2">
          <span className="shrink-0 font-mono text-chat-code font-medium">{item.token}</span>
          {item.description ? (
            <span className="min-w-0 truncate text-xs text-muted-foreground">{item.description}</span>
          ) : null}
        </span>
      ) : (
        <span className="min-w-0 flex-1">
          <span className="block truncate font-mono text-chat-code font-medium">{item.token}</span>
          {second ? (
            <span className={cn('block truncate text-xs text-muted-foreground', row === 'c' && item.hint && 'font-mono')}>
              {second}
            </span>
          ) : null}
        </span>
      )}
      {item.scope && row === 'c' ? <SourceIcon scope={item.scope} /> : null}
      {item.scope && row === 'b' ? (
        <span className="shrink-0 rounded-xs bg-accent px-1.5 text-xs text-muted-foreground">
          {item.scope}
        </span>
      ) : null}
      {item.scope && !row ? <span className="shrink-0 pt-0.5 text-xs text-muted-foreground">{item.scope}</span> : null}
    </div>
  )
}

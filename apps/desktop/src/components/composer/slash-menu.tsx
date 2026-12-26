import {
  ArrowRotateCwIcon,
  CodeSquareSlashIcon,
  FileDocumentIcon,
  FolderIcon,
  ToolsSkillsIcon
} from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { useEffect, useRef, type RefObject } from 'react'
import { cn } from '@/lib/class-names'
import type { FileMentionItem, SlashItemView } from './composer-view'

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

type MenuItem = SlashItemView | FileMentionItem

type ComposerMenuProps = {
  files: boolean
  id: string
  items: MenuItem[]
  /** One muted line under the rows. */
  status?: string
  /** Offered as the last row; it is an option the keys reach like the others. */
  retry?: boolean
  activeIndex: number
  onActiveIndexChange: (index: number) => void
  onChoose: (item: MenuItem) => void
  onRetry?: () => void
  onManage?: () => void
  manageRef?: RefObject<HTMLButtonElement | null>
  onReturn?: () => void
}

/**
 * The list above the composer while the caret ends a `/query` or `@path`. The textarea keeps focus and
 * drives it with the arrow keys, Enter or Tab, and Esc (`Composer`).
 */
export function ComposerMenu({
  files,
  id,
  items,
  status,
  retry,
  activeIndex,
  onActiveIndexChange,
  onChoose,
  onRetry,
  onManage,
  manageRef,
  onReturn
}: ComposerMenuProps) {
  const list = useRef<HTMLDivElement>(null)

  // Bring the highlighted row into view by scrolling the list alone, never the page around it.
  useEffect(() => {
    const box = list.current
    const row = box?.querySelector<HTMLElement>(`#${CSS.escape(optionId(id, activeIndex))}`)
    if (!box || !row) return
    const top = row.offsetTop
    if (top < box.scrollTop) box.scrollTop = top
    else if (top + row.offsetHeight > box.scrollTop + box.clientHeight)
      box.scrollTop = top + row.offsetHeight - box.clientHeight
  }, [id, activeIndex])

  const hinted = items[activeIndex]
  const groups = [
    { kind: 'path', title: 'Workspace' },
    { kind: 'command', title: 'Commands' },
    { kind: 'skill', title: 'Skills' }
  ] as const

  return (
    <div
      data-slot={files ? 'file-mention-menu' : 'slash-menu'}
      className="surface-floating absolute inset-x-0 bottom-full mb-2 flex flex-col overflow-hidden"
    >
      <div
        ref={list}
        id={id}
        role="listbox"
        aria-label={files ? 'Workspace files and folders' : 'Commands and Skills'}
        className="relative max-h-72 min-h-0 overflow-y-auto overscroll-contain p-1"
      >
        {groups.map(({ kind, title }) => {
          const rows = items.flatMap((item, index) => (item.kind === kind ? [{ item, index }] : []))
          if (rows.length === 0) return null
          const headingId = `${id}-${kind}`
          return (
            <div key={kind} role="group" aria-labelledby={headingId}>
              <p id={headingId} className="menu-label flex items-center justify-between gap-2">
                {title}
              </p>
              {rows.map(({ item, index }) => (
                <ComposerOption
                  key={item.id}
                  id={optionId(id, index)}
                  item={item}
                  active={index === activeIndex}
                  onHover={() => onActiveIndexChange(index)}
                  onChoose={() => onChoose(item)}
                />
              ))}
            </div>
          )
        })}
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
      {/* Present while empty, so assistive technology announces a status that appears. */}
      <p
        role="status"
        data-slot="slash-menu-status"
        className={cn(
          'px-3 py-1.5 text-xs text-muted-foreground empty:hidden',
          // With nothing but Retry in the list, the reason reads before it.
          retry && !items.length && 'order-first pb-0'
        )}
      >
        {status}
      </p>
      {onManage && (
        <div className="flex flex-wrap items-center justify-between gap-2 border-t px-3 py-2 text-xs text-muted-foreground">
          <span className="flex items-center gap-1.5">
            {items.length > 0 ? (
              <>
                <Kbd>↑</Kbd>
                <Kbd>↓</Kbd> Move <Kbd>Enter</Kbd> Select
              </>
            ) : (
              <>
                <Kbd>Tab</Kbd> Manage
              </>
            )}
            <Kbd>Esc</Kbd> Close
          </span>
          <Button
            ref={manageRef}
            variant="ghost"
            size="xs"
            onMouseDown={(event) => event.preventDefault()}
            onClick={onManage}
            onKeyDown={(event) => {
              if (event.key === 'Escape' || event.key === 'ArrowUp') {
                event.preventDefault()
                onReturn?.()
              }
            }}
          >
            Manage extensions
          </Button>
        </div>
      )}
      {hinted?.hint ? (
        <p
          id={slashHintId(id)}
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
export const slashHintId = (menuId: string) => `${menuId}-hint`

function ComposerOption({
  id,
  item,
  active,
  onHover,
  onChoose
}: {
  id: string
  item: MenuItem
  active: boolean
  onHover: () => void
  onChoose: () => void
}) {
  const Icon =
    item.kind === 'path'
      ? item.folder
        ? FolderIcon
        : FileDocumentIcon
      : item.kind === 'skill'
        ? ToolsSkillsIcon
        : CodeSquareSlashIcon
  return (
    <div
      id={id}
      role="option"
      aria-selected={active}
      aria-label={item.kind === 'path' ? item.path : undefined}
      aria-description={item.kind === 'path' ? (item.folder ? 'Folder' : 'File') : undefined}
      title={item.kind === 'path' ? item.path : undefined}
      data-selected={active}
      // Keep focus in the textarea.
      onMouseDown={(event) => event.preventDefault()}
      onMouseMove={active ? undefined : onHover}
      onClick={onChoose}
      className={cn('menu-item items-start', item.description && 'py-1.5')}
    >
      <Icon className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
      <span className="min-w-0 flex-1">
        <span data-slot="slash-option-token" className="block truncate font-mono text-chat-code font-medium">
          {item.token}
        </span>
        {item.description ? (
          <span className="block truncate text-xs text-muted-foreground">{item.description}</span>
        ) : null}
      </span>
      {item.scope ? (
        <span className="max-w-1/3 shrink-0 truncate pt-0.5 text-xs text-muted-foreground">{item.scope}</span>
      ) : null}
    </div>
  )
}

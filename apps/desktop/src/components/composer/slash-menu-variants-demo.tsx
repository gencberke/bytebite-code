// Fixture support for the slash menu's pending variants (GEN-75), kept out of the product
// `SlashMenu`: a still picture of the menu above a composer, the first row highlighted.
import { CodeSquareSlashIcon, FolderIcon, PluginIcon, ToolsSkillsIcon, UserIcon } from '@/components/ui/icons'
import { Fragment, type ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import type { SlashItemView } from './composer-view'

/** Variants still waiting for the owner. Absent, a part shows the recommended design. */
export type SlashMenuDesign = {
  /** `b`: one-line rows with a source badge. `c`: the hint as the second line, the source as an icon. */
  row?: 'b' | 'c'
  /** `b`: Skills grouped by source. `c`: one flat list. */
  sections?: 'b' | 'c'
  /** `b`: placeholder rows while loading. `c`: an "Updating" marker while the earlier list stays. */
  states?: 'b' | 'c'
}

/** The composer with a variant of its menu open above it. */
export function SlashMenuVariant({
  items,
  status,
  design,
  children
}: {
  items: SlashItemView[]
  status?: string
  design: SlashMenuDesign
  /** The composer the menu opens over. */
  children: ReactNode
}) {
  const hinted = items[0]
  const loadingRows = design.states === 'b' && status !== undefined && items.length === 0
  const heading = (item: SlashItemView, index: number) => {
    if (design.sections === 'c') return undefined
    if (design.sections === 'b' && item.kind === 'skill') {
      const previous = items[index - 1]
      const source = item.scope ?? 'Skills'
      return previous?.kind === 'skill' && (previous.scope ?? 'Skills') === source ? undefined : source
    }
    return slashHeading(items, index)
  }
  return (
    <div className="relative">
      <div className="surface-floating absolute inset-x-0 bottom-full mb-2 flex flex-col overflow-hidden">
        <div role="listbox" aria-label="Commands and Skills" className="max-h-72 min-h-0 overflow-y-auto p-1">
          {items.map((item, index) => {
            const title = heading(item, index)
            return (
              <Fragment key={item.id}>
                {title ? (
                  <p role="presentation" className="menu-label flex items-center justify-between gap-2">
                    {title}
                    {design.states === 'c' && status && index === 0 ? (
                      <span className="font-normal">{status}</span>
                    ) : null}
                  </p>
                ) : null}
                <VariantRow item={item} row={design.row} active={index === 0} />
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
        </div>
        {hinted?.hint && design.row !== 'c' ? (
          <p className="truncate border-t border-border px-3 py-1.5 font-mono text-xs text-muted-foreground">
            {hinted.token} {hinted.hint}
          </p>
        ) : null}
      </div>
      {children}
    </div>
  )
}

function SourceIcon({ scope }: { scope: string }) {
  const Icon = scope === 'Project' ? FolderIcon : scope === 'User' ? UserIcon : PluginIcon
  return (
    <span title={scope} className="shrink-0 pt-0.5">
      <Icon className="size-3.5 text-muted-foreground" aria-label={scope} />
    </span>
  )
}

function VariantRow({ item, row, active }: { item: SlashItemView; row?: 'b' | 'c'; active: boolean }) {
  const Icon = item.kind === 'skill' ? ToolsSkillsIcon : CodeSquareSlashIcon
  const second = row === 'c' ? (item.hint ?? item.description) : item.description
  return (
    <div
      role="option"
      aria-selected={active}
      data-selected={active}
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
        <span className="shrink-0 rounded-xs bg-accent px-1.5 text-xs text-muted-foreground">{item.scope}</span>
      ) : null}
      {item.scope && !row ? <span className="shrink-0 pt-0.5 text-xs text-muted-foreground">{item.scope}</span> : null}
    </div>
  )
}

/** The heading a row starts: Commands before the first command, Skills before the first Skill. */
function slashHeading(items: SlashItemView[], index: number) {
  const item = items[index]
  const previous = items[index - 1]
  if (!item) return undefined
  if (item.kind === 'command') return index === 0 ? 'Commands' : undefined
  return previous?.kind === 'skill' ? undefined : 'Skills'
}

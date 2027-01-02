import type { ComponentType, ReactNode } from 'react'
import {
  ContextMenuItem,
  ContextMenuPortal,
  ContextMenuRadioGroup,
  ContextMenuRadioItem,
  ContextMenuSeparator,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger
} from '@/components/ui/context-menu'
import {
  DropdownMenuItem,
  DropdownMenuPortal,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger
} from '@/components/ui/dropdown-menu'
import { ArrowDownIcon, ArrowUpIcon, PencilIcon, PinIcon, SortIcon, TrashIcon, UnpinIcon } from '@/components/ui/icons'
import { projectSorts, type ProjectSort } from '@/lib/project-sort'
import { projectSortLabels, sidebarLabels } from './session-list-wording'

export type ProjectMenuActions = {
  pinned: boolean
  onRename: () => void
  onPin: () => void
  /** Absent at that end of the list. */
  onMoveUp?: () => void
  onMoveDown?: () => void
  onRemove: () => void
}

export type ProjectSortChoice = { value: ProjectSort; onChange: (sort: ProjectSort) => void }

type MenuParts = {
  Item: ComponentType<{
    variant?: 'default' | 'destructive'
    disabled?: boolean
    onSelect?: () => void
    children: ReactNode
  }>
  Separator: ComponentType
  Sub: ComponentType<{ children: ReactNode }>
  SubTrigger: ComponentType<{ children: ReactNode }>
  Portal: ComponentType<{ children: ReactNode }>
  SubContent: ComponentType<{ className?: string; children: ReactNode }>
  RadioGroup: ComponentType<{ value: string; onValueChange: (value: string) => void; children: ReactNode }>
  RadioItem: ComponentType<{ value: string; children: ReactNode }>
}

const dropdownParts: MenuParts = {
  Item: DropdownMenuItem,
  Separator: DropdownMenuSeparator,
  Sub: DropdownMenuSub,
  SubTrigger: DropdownMenuSubTrigger,
  Portal: DropdownMenuPortal,
  SubContent: DropdownMenuSubContent,
  RadioGroup: DropdownMenuRadioGroup,
  RadioItem: DropdownMenuRadioItem
}
const contextParts: MenuParts = {
  Item: ContextMenuItem,
  Separator: ContextMenuSeparator,
  Sub: ContextMenuSub,
  SubTrigger: ContextMenuSubTrigger,
  Portal: ContextMenuPortal,
  SubContent: ContextMenuSubContent,
  RadioGroup: ContextMenuRadioGroup,
  RadioItem: ContextMenuRadioItem
}

/** One list for the Project's "···" and its right-click. Another computer's Project offers its order alone. */
export function ProjectMenuItems({
  kind,
  actions,
  sort
}: {
  kind: 'dropdown' | 'context'
  actions?: ProjectMenuActions
  sort?: ProjectSortChoice
}) {
  const { Item, Separator, Sub, SubTrigger, Portal, SubContent, RadioGroup, RadioItem } =
    kind === 'dropdown' ? dropdownParts : contextParts
  return (
    <>
      {actions ? (
        <>
          <Item onSelect={actions.onRename}>
            <PencilIcon />
            Rename
          </Item>
          <Item onSelect={actions.onPin}>
            {actions.pinned ? <UnpinIcon /> : <PinIcon />}
            {actions.pinned ? 'Unpin' : 'Pin'}
          </Item>
          <Item disabled={!actions.onMoveUp} onSelect={actions.onMoveUp}>
            <ArrowUpIcon />
            Move up
          </Item>
          <Item disabled={!actions.onMoveDown} onSelect={actions.onMoveDown}>
            <ArrowDownIcon />
            Move down
          </Item>
        </>
      ) : null}
      {sort ? (
        <Sub>
          <SubTrigger>
            <SortIcon />
            {sidebarLabels.sortSessions}
          </SubTrigger>
          <Portal>
            <SubContent className="min-w-40">
              <RadioGroup
                value={sort.value}
                onValueChange={(value) => {
                  const chosen = projectSorts.find((id) => id === value)
                  if (chosen) sort.onChange(chosen)
                }}
              >
                {projectSorts.map((id) => (
                  <RadioItem key={id} value={id}>
                    {projectSortLabels[id]}
                  </RadioItem>
                ))}
              </RadioGroup>
            </SubContent>
          </Portal>
        </Sub>
      ) : null}
      {actions ? (
        <>
          <Separator />
          <Item variant="destructive" onSelect={actions.onRemove}>
            <TrashIcon />
            Remove…
          </Item>
        </>
      ) : null}
    </>
  )
}

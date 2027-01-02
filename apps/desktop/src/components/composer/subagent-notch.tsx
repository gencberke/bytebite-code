import { RowButton } from '@/components/ui/row-button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import {
  ChildWorkStack,
  STACKED_MARKS,
  childWorkGroupBadge,
  type ChildWorkGroupItem
} from '@/components/session-timeline/child-work-row'
import { childWorkStateLabel } from '@/components/session-timeline/child-work-wording'

const wording = {
  title: 'Subagents',
  unread: 'Could not read the subagents. Open the list to try again.',
  stale: 'Could not refresh. Last known state:'
}

/**
 * A notch on the composer's top left corner: the same stacked marks and badge as a group's header
 * in the chat, so who works stays in sight while the lines are scrolled away (owner, 2027-01-02).
 * It opens the Subagents tab. Names and states are in the tooltip.
 */
export function SubagentNotch({
  items,
  stale = false,
  onOpen
}: {
  /** One entry per subagent: its latest task. */
  items: Pick<ChildWorkGroupItem, 'child' | 'providerMark'>[]
  /** The list could not be read: the entries are the last known ones. */
  stale?: boolean
  onOpen?: () => void
}) {
  if (!items.length && !stale) return null
  const states = items.map(({ child }) => `${child.title}: ${childWorkStateLabel(child)}`)
  const note = stale ? (items.length ? wording.stale : wording.unread) : undefined
  return (
    <div className="mx-composer-tray -mb-composer-overlap flex">
      <Tooltip>
        <TooltipTrigger asChild>
          <RowButton
            data-slot="subagent-notch"
            aria-label={[`${wording.title}.`, note, states.join(', ')].filter(Boolean).join(' ')}
            onClick={onOpen}
            className="w-auto gap-2 rounded-t-lg rounded-b-none surface-card px-2 pt-1 pb-4 text-xs text-muted-foreground"
          >
            <ChildWorkStack
              marks={items.map(({ providerMark }) => providerMark)}
              state={stale ? 'neutral' : childWorkGroupBadge(items.map(({ child }) => child))}
            />
            {items.length > STACKED_MARKS ? (
              <span className="tabular-nums">+{items.length - STACKED_MARKS}</span>
            ) : null}
          </RowButton>
        </TooltipTrigger>
        <TooltipContent side="top" align="start">
          {note ? <p>{note}</p> : null}
          {states.map((state, index) => (
            <p key={items[index]!.child.id}>{state}</p>
          ))}
        </TooltipContent>
      </Tooltip>
    </div>
  )
}

import {
  CheckCircleIcon,
  CircleDashedIcon,
  ClockIcon,
  EmptyCircleIcon,
  LockCircleIcon,
  PauseCircleIcon,
  QuestionMarkCircleIcon,
  RecordIcon,
  XCircleIcon
} from './icons'
import { cn } from '@/lib/class-names'

const marks = {
  working: [RecordIcon, 'text-agent-working'],
  background: [RecordIcon, 'text-muted-foreground'],
  done: [CheckCircleIcon, 'text-status-success'],
  failed: [RecordIcon, 'text-destructive'],
  error: [XCircleIcon, 'text-destructive'],
  'needs-answer': [QuestionMarkCircleIcon, 'text-agent-question'],
  'needs-approval': [LockCircleIcon, 'text-agent-question'],
  paused: [PauseCircleIcon, 'text-muted-foreground'],
  limited: [ClockIcon, 'text-status-warning'],
  'delivery-unconfirmed': [CircleDashedIcon, 'text-status-warning'],
  pending: [EmptyCircleIcon, 'text-chat-foreground-faint']
} as const

export type ActivityState = keyof typeof marks

/** Shared Session, Turn and task glyph. The label is optional when adjoining text names the state. */
export function ActivityMark({
  state,
  className,
  label
}: {
  state: ActivityState
  className?: string
  label?: string
}) {
  const [Icon, color] = marks[state]
  const working = state === 'working' || state === 'background'
  return (
    <Icon
      data-slot={working ? 'working-ring' : 'activity-mark'}
      data-activity={state}
      aria-hidden={label ? undefined : true}
      aria-label={label}
      role={label ? 'img' : undefined}
      className={cn('size-4 shrink-0', color, className)}
    />
  )
}

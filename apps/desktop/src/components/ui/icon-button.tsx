import type { ComponentProps, ReactNode } from 'react'
import { Button } from './button'
import { Tooltip, TooltipContent, TooltipHint, TooltipTrigger } from './tooltip'

const iconSize = { '2xs': 'icon-2xs', xs: 'icon-xs', sm: 'icon-sm', md: 'icon', lg: 'icon-lg' } as const

type IconButtonProps = Omit<ComponentProps<typeof Button>, 'size' | 'aria-label'> & {
  /** Names the control: its accessible name and, unless `tooltip` says otherwise, its tooltip. */
  label: string
  /** A shorter tooltip when the name repeats what the row already shows ("Session actions"). */
  tooltip?: string
  /** Printed after the tooltip's text, such as a shortcut hint. */
  hint?: ReactNode
  /** The control height (STYLEGUIDE, Controls). */
  size?: keyof typeof iconSize
  side?: ComponentProps<typeof TooltipContent>['side']
  /** Controls the tooltip, for a control that confirms its own action there ("Copied"). */
  tooltipOpen?: boolean
  onTooltipOpenChange?: (open: boolean) => void
}

/**
 * A button that shows only an icon. The label is required, so an icon-only control always
 * has a name for assistive technology and a tooltip for everyone else. It can be the child
 * of a menu or popover trigger (`asChild`): the trigger's state stays on the button.
 */
function IconButton({
  label,
  tooltip,
  hint,
  size = 'sm',
  side = 'bottom',
  variant = 'ghost',
  tooltipOpen,
  onTooltipOpenChange,
  children,
  ...props
}: IconButtonProps) {
  return (
    <Tooltip open={tooltipOpen} onOpenChange={onTooltipOpenChange}>
      <TooltipTrigger asChild>
        <Button variant={variant} size={iconSize[size]} aria-label={label} {...props}>
          {children}
        </Button>
      </TooltipTrigger>
      <TooltipContent side={side}>
        {tooltip ?? label}
        {hint ? <TooltipHint>{hint}</TooltipHint> : null}
      </TooltipContent>
    </Tooltip>
  )
}

export { IconButton }

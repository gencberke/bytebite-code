import type { ActivityFilters, FilterOption } from '@/lib/activity-filters'
import { withFilter } from '@/lib/activity-filters'
import { cn } from '@/lib/class-names'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { DesktopIcon, LaptopIcon } from '@/components/ui/icons'

/**
 * The computers Activity lists. One computer leaves nothing to choose, unless a saved choice names another.
 * An icon until some are chosen; the choice then names itself, since it hides Sessions.
 */
export function ActivityDeviceFilter({
  filters,
  devices,
  onChange
}: {
  filters: ActivityFilters
  devices: FilterOption[]
  onChange: (filters: ActivityFilters) => void
}) {
  const chosen = filters.environment ?? []
  if (devices.length < 2 && !chosen.length) return null
  const only = devices.find((device) => device.id === chosen[0])
  const label = !chosen.length
    ? 'All computers'
    : chosen.length > 1
      ? `${chosen.length} computers`
      : (only?.label ?? 'Unavailable computer')
  const Icon = chosen.length === 1 && only?.laptop ? LaptopIcon : DesktopIcon
  const choose = (values: string[]) => onChange(withFilter(filters, 'environment', values))
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <IconButton
          size="xs"
          variant={chosen.length ? 'secondary' : 'ghost'}
          className={cn(chosen.length > 0 && 'w-auto min-w-0 gap-1 px-1.5 text-xs font-normal')}
          label={`Computers, ${label}`}
          tooltip={label}
        >
          <Icon />
          {chosen.length > 0 && <span className="truncate">{label}</span>}
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-52">
        <DropdownMenuCheckboxItem checked={!chosen.length} onCheckedChange={() => choose([])}>
          All computers
        </DropdownMenuCheckboxItem>
        <DropdownMenuSeparator />
        {devices.map(({ id, label, laptop }) => {
          const Device = laptop ? LaptopIcon : DesktopIcon
          return (
            <DropdownMenuCheckboxItem
              key={id}
              checked={chosen.includes(id)}
              onSelect={(event) => event.preventDefault()}
              onCheckedChange={(on) => choose(on ? [...chosen, id] : chosen.filter((item) => item !== id))}
            >
              <Device />
              <span className="truncate">{label}</span>
            </DropdownMenuCheckboxItem>
          )
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

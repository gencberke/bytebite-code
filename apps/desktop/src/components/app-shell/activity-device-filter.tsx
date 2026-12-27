import type { ActivityFilters, FilterOption } from '@/lib/activity-filters'
import { withFilter } from '@/lib/activity-filters'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { ChevronDownMdIcon, DesktopIcon, LaptopIcon } from '@/components/ui/icons'

/** The computers Activity lists. One computer leaves nothing to choose, unless a saved choice names another. */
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
    ? 'All devices'
    : chosen.length > 1
      ? `${chosen.length} devices`
      : (only?.label ?? 'Unavailable device')
  const Icon = chosen.length === 1 && only?.laptop ? LaptopIcon : DesktopIcon
  const choose = (values: string[]) => onChange(withFilter(filters, 'environment', values))
  return (
    <div className="flex text-sidebar-secondary-foreground">
      <DropdownMenu modal={false}>
        <DropdownMenuTrigger asChild>
          <Button
            size="xs"
            variant={chosen.length ? 'secondary' : 'ghost'}
            className="min-w-0 font-normal has-[>svg]:px-2"
            aria-label={`Devices, ${label}`}
          >
            <Icon />
            <span className="truncate">{label}</span>
            <ChevronDownMdIcon />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="w-52">
          <DropdownMenuCheckboxItem checked={!chosen.length} onCheckedChange={() => choose([])}>
            All devices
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
    </div>
  )
}

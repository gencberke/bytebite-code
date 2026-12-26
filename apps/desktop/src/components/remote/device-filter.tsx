import { Button } from '@/components/ui/button'

/** Narrows a phone's Session list to one computer. */
export function DeviceFilter({
  devices,
  only,
  onChange
}: {
  devices: { id: string; name: string }[]
  only?: string
  onChange(id?: string): void
}) {
  return (
    <div
      role="group"
      aria-label="Show sessions from"
      data-slot="device-filter"
      className="flex shrink-0 gap-2 overflow-x-auto scrollbar-none px-4 pt-1 pb-3"
    >
      {[{ id: undefined, name: 'All' }, ...devices].map(({ id, name }) => (
        <Button
          key={id ?? 'all'}
          size="sm"
          variant={only === id ? 'default' : 'outline'}
          aria-pressed={only === id}
          onClick={() => onChange(id)}
          className="max-w-48 shrink-0"
        >
          <bdi className="truncate">{name}</bdi>
        </Button>
      ))}
    </div>
  )
}

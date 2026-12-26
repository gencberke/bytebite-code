import { useContext, useState, createContext, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { CheckLgIcon, SettingsIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { deviceIcon, type DeviceKind } from './remote-view'
import { Popover, PopoverTrigger, PopoverContent } from '@/components/ui/popover'

export type Computer = { id: string; name: string; kind?: DeviceKind; online: boolean; selected: boolean }
export type EnvironmentMenu = {
  /** The computer on screen, as `computers` names it. */
  id: string
  name: string
  kind?: DeviceKind
  /** The computer on screen is known to be off or closed, rather than reconnecting. */
  offline?: boolean
  computers: Computer[]
  busy: boolean
  error?: string
  onShow(): void
  onSelect(id: string): void
  onManage(): void
}

export const EnvironmentContext = createContext<EnvironmentMenu | undefined>(undefined)

export function ComputerPicker({ menu }: { menu: EnvironmentMenu }) {
  const [open, setOpen] = useState(false)
  const Current = deviceIcon(menu.kind)
  const choose = (run: () => void) => {
    setOpen(false)
    run()
  }
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (next) menu.onShow()
      }}
    >
      <PopoverTrigger asChild>
        <Button
          size="xs"
          variant="ghost"
          aria-label={'Environment, ' + menu.name}
          disabled={menu.busy}
          className="max-w-52"
        >
          <Current />
          <bdi className="truncate">{menu.name}</bdi>
        </Button>
      </PopoverTrigger>
      <PopoverContent
        className="max-h-80 max-w-[calc(100vw-2rem)] overflow-y-auto p-1 text-row"
        aria-label="Choose environment"
      >
        <div className="px-2 py-1.5 text-xs text-muted-foreground">Environment</div>
        {menu.computers.map((computer) => {
          const Icon = deviceIcon(computer.kind)
          return (
            <RowButton
              key={computer.id}
              variant="menu"
              aria-current={computer.selected}
              disabled={!computer.online && !computer.selected}
              onClick={() => choose(() => menu.onSelect(computer.id))}
            >
              <Icon className="size-4" />
              <bdi className="min-w-0 flex-1 truncate">{computer.name}</bdi>
              {!computer.online && <span className="text-xs text-muted-foreground">Offline</span>}
              {computer.selected && <CheckLgIcon className="size-4" />}
            </RowButton>
          )
        })}
        {menu.error && (
          <p role="alert" className="px-2 py-1 text-xs text-destructive">
            {menu.error}
          </p>
        )}
        <div className="my-1 border-t" />
        <RowButton variant="menu" onClick={() => choose(menu.onManage)}>
          <SettingsIcon className="size-4" />
          Devices…
        </RowButton>
      </PopoverContent>
    </Popover>
  )
}

export function LaunchActions({ children }: { children?: ReactNode }) {
  const menu = useContext(EnvironmentContext)
  if (!menu) return children
  return (
    <>
      <ComputerPicker menu={menu} />
      {children && (
        <>
          <span aria-hidden="true" className="text-muted-foreground">
            ·
          </span>
          {children}
        </>
      )}
    </>
  )
}

import { useContext, useState, createContext, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { ComputerIcon, CheckLgIcon, SettingsIcon, PlusIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { Input } from '@/components/ui/input'
import { Popover, PopoverTrigger, PopoverContent } from '@/components/ui/popover'

export function ConnectComputer({ origin, onConnect }: { origin: string; onConnect(origin: string): Promise<void> }) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={async (event) => {
        event.preventDefault()
        const address = new FormData(event.currentTarget).get('origin')
        if (busy || typeof address !== 'string') return
        setBusy(true)
        setError('')
        try {
          await onConnect(address)
        } catch (cause) {
          setError(cause instanceof Error ? cause.message : String(cause))
        } finally {
          setBusy(false)
        }
      }}
    >
      <label className="flex flex-col gap-1 text-xs">
        Server address
        <Input name="origin" type="url" placeholder="https://" autoComplete="off" required defaultValue={origin} />
      </label>
      <p className="text-xs text-muted-foreground">
        Sign in on a server you trust to pair another computer. This won’t enable incoming access.
      </p>
      {error && (
        <p role="alert" className="text-xs text-destructive wrap-anywhere">
          {error}
        </p>
      )}
      <Button type="submit" size="sm" disabled={busy}>
        {busy ? 'Opening…' : 'Connect to a computer…'}
      </Button>
    </form>
  )
}

export type Computer = { id: string; name: string; online: boolean; selected: boolean }
export type EnvironmentMenu = {
  name: string
  computers: Computer[]
  busy: boolean
  error?: string
  onShow(): void
  onSelect(id: string): void
  onManage(): void
  onAccount?(): void
}

export const EnvironmentContext = createContext<EnvironmentMenu | undefined>(undefined)

export function ComputerPicker({ menu }: { menu: EnvironmentMenu }) {
  const [open, setOpen] = useState(false)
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
          <ComputerIcon />
          <bdi className="truncate">{menu.name}</bdi>
        </Button>
      </PopoverTrigger>
      <PopoverContent
        className="max-h-80 max-w-[calc(100vw-2rem)] overflow-y-auto p-1 text-row"
        aria-label="Choose environment"
      >
        <div className="px-2 py-1.5 text-xs text-muted-foreground">Environment</div>
        {menu.computers.map((computer) => (
          <RowButton
            key={computer.id}
            variant="menu"
            aria-current={computer.selected}
            disabled={!computer.online && !computer.selected}
            onClick={() => choose(() => menu.onSelect(computer.id))}
          >
            <ComputerIcon className="size-4" />
            <bdi className="min-w-0 flex-1 truncate">{computer.name}</bdi>
            {!computer.online && <span className="text-xs text-muted-foreground">Offline</span>}
            {computer.selected && <CheckLgIcon className="size-4" />}
          </RowButton>
        ))}
        {menu.error && (
          <p role="alert" className="px-2 py-1 text-xs text-destructive">
            {menu.error}
          </p>
        )}
        <div className="my-1 border-t" />
        <RowButton variant="menu" onClick={() => choose(menu.onManage)}>
          <PlusIcon className="size-4" />
          Pair a computer…
        </RowButton>
        {menu.onAccount && (
          <RowButton variant="menu" onClick={() => choose(menu.onAccount!)}>
            <SettingsIcon className="size-4" />
            Account and devices
          </RowButton>
        )}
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

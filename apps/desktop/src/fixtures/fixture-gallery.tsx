import { Moon, Sun } from 'lucide-react'
import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'
import type { FixtureModule } from './fixture-registry'
import { fixtureFiles } from './fixture-registry'

type Theme = 'light' | 'dark'

/** `system` follows prefers-reduced-motion; the others override it (see motion variants in main.css). */
type Motion = 'system' | 'full' | 'reduced'

const nextMotion: Record<Motion, Motion> = { system: 'full', full: 'reduced', reduced: 'system' }

/** The color theme (main.css, Color themes). Neutral sets no attribute. */
type Palette = 'neutral' | 'warm' | 'cool'

const nextPalette: Record<Palette, Palette> = { neutral: 'warm', warm: 'cool', cool: 'neutral' }

type GalleryLocation = {
  fileId: string | null
  stateId: string | null
  theme: Theme
  motion: Motion
  palette: Palette
  /** One state alone, without the gallery's list and frame, for app/design capture pairs. */
  bare: boolean
}

function readLocation(): GalleryLocation {
  const params = new URLSearchParams(window.location.search)
  return {
    fileId: params.get('file'),
    stateId: params.get('state'),
    theme: params.get('theme') === 'dark' ? 'dark' : 'light',
    motion:
      params.get('motion') === 'full' || params.get('motion') === 'reduced'
        ? (params.get('motion') as Motion)
        : 'system',
    palette:
      params.get('palette') === 'warm' || params.get('palette') === 'cool'
        ? (params.get('palette') as Palette)
        : 'neutral',
    bare: params.get('bare') === '1'
  }
}

function writeLocation({ fileId, stateId, theme, motion, palette, bare }: GalleryLocation) {
  const params = new URLSearchParams()
  if (fileId) params.set('file', fileId)
  if (stateId) params.set('state', stateId)
  params.set('theme', theme)
  if (motion !== 'system') params.set('motion', motion)
  if (palette !== 'neutral') params.set('palette', palette)
  if (bare) params.set('bare', '1')
  window.history.replaceState(null, '', `?${params.toString()}`)
}

type LoadState =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'ready'; module: FixtureModule }
  | { status: 'error'; message: string }

/**
 * Dev page listing every `*.fixture.tsx` under src/. The URL carries the selection
 * (`?file=components/ui/button&theme=dark`) so a state can be reopened or captured directly.
 */
export function FixtureGallery() {
  const [location, setLocation] = useState(readLocation)
  const [load, setLoad] = useState<LoadState>({ status: 'idle' })
  const selected = fixtureFiles.find((file) => file.id === location.fileId) ?? null

  useEffect(() => {
    document.documentElement.classList.toggle('dark', location.theme === 'dark')
    if (location.motion === 'system') delete document.documentElement.dataset.motion
    else document.documentElement.dataset.motion = location.motion
    if (location.palette === 'neutral') delete document.documentElement.dataset.palette
    else document.documentElement.dataset.palette = location.palette
    writeLocation(location)
  }, [location])

  useEffect(() => {
    if (!selected) {
      setLoad({ status: 'idle' })
      return
    }
    let cancelled = false
    setLoad({ status: 'loading' })
    selected
      .load()
      .then((module) => !cancelled && setLoad({ status: 'ready', module }))
      .catch((error: unknown) => !cancelled && setLoad({ status: 'error', message: String(error) }))
    return () => {
      cancelled = true
    }
  }, [selected])

  const select = (fileId: string) => setLocation((current) => ({ ...current, fileId, stateId: null }))
  const toggleTheme = () =>
    setLocation((current) => ({
      ...current,
      theme: current.theme === 'dark' ? 'light' : 'dark'
    }))

  if (location.bare && load.status === 'ready' && location.stateId) {
    const fixture = load.module[location.stateId]
    return (
      <main data-fixture-state={fixture ? 'ready' : 'error'} className="h-dvh overflow-hidden bg-background text-foreground">
        <div data-fixture-root className="inline-block" style={fixture?.width ? { width: fixture.width } : undefined}>
          {fixture?.render()}
        </div>
      </main>
    )
  }

  return (
    <div className="flex h-dvh">
      <nav className="flex w-72 shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground">
        <div className="flex h-9 items-center justify-between border-b border-sidebar-border px-3">
          <span className="text-2xs font-semibold tracking-wider text-muted-foreground uppercase">Fixtures</span>
          <div className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="xs"
              onClick={() => setLocation((current) => ({ ...current, motion: nextMotion[current.motion] }))}
              aria-label="Switch motion"
              className="text-muted-foreground"
            >
              Motion: {location.motion}
            </Button>
            <Button
              variant="ghost"
              size="xs"
              onClick={() => setLocation((current) => ({ ...current, palette: nextPalette[current.palette] }))}
              aria-label="Switch color theme"
              className="text-muted-foreground"
            >
              {location.palette}
            </Button>
            <Button
              variant="ghost"
              size="icon-xs"
              onClick={toggleTheme}
              aria-label={location.theme === 'dark' ? 'Switch to light' : 'Switch to dark'}
            >
              {location.theme === 'dark' ? <Sun /> : <Moon />}
            </Button>
          </div>
        </div>
        <ul className="flex-1 overflow-y-auto p-1.5">
          {fixtureFiles.map((file) => (
            <li key={file.id}>
              <button
                type="button"
                data-current={file.id === selected?.id}
                onClick={() => select(file.id)}
                className={cn(
                  'w-full rounded-md px-2 py-1 text-left font-mono text-xs break-all',
                  'hover:bg-sidebar-accent data-[current=true]:bg-sidebar-accent',
                  'focus-visible:ring-2 focus-visible:ring-sidebar-ring focus-visible:outline-none'
                )}
              >
                {file.id}
              </button>
            </li>
          ))}
        </ul>
      </nav>
      <main className="flex-1 overflow-auto p-6" data-fixture-state={load.status}>
        <FixtureFileView load={load} hasSelection={selected !== null} stateId={location.stateId} />
      </main>
    </div>
  )
}

function FixtureFileView({
  load,
  hasSelection,
  stateId
}: {
  load: LoadState
  hasSelection: boolean
  stateId: string | null
}) {
  if (!hasSelection) {
    return <p className="text-sm text-muted-foreground">Select a fixture file.</p>
  }
  if (load.status === 'error') {
    return <p className="text-sm text-destructive">Could not load fixtures: {load.message}</p>
  }
  if (load.status !== 'ready') return null

  return (
    <div className="flex flex-col gap-6">
      {Object.entries(load.module)
        .filter(([name]) => !stateId || name === stateId)
        .map(([name, fixture]) => (
          <section key={name} className="flex flex-col gap-2">
            <h2 className="text-2xs font-semibold tracking-wider text-muted-foreground uppercase">{name}</h2>
            <div
              className="inline-block self-start rounded-xl border bg-background p-4 text-foreground"
              style={fixture.width ? { width: fixture.width } : undefined}
            >
              {fixture.render()}
            </div>
          </section>
        ))}
    </div>
  )
}

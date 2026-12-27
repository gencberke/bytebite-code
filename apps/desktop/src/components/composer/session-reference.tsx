import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode
} from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ChatIcon, XIcon } from '@/components/ui/icons'
import { splitSessionReferences, withSessionReferences } from '@/lib/session-reference-text'

type SessionNavigation = {
  source: {
    read: () => { sessions: readonly { id: string; title: string }[] }
    subscribe: (listener: () => void) => () => void
  }
  onOpen: (id: string, archived?: boolean) => void
  resolveArchived?: (id: string, signal: AbortSignal) => Promise<string | undefined>
  onReconnect?: (listener: () => void) => () => void
  resolveDrop?: (key: string) => string | undefined
}

const Navigation = createContext<SessionNavigation | undefined>(undefined)

export function SessionReferenceProvider({
  children,
  source,
  onOpen,
  resolveArchived,
  onReconnect,
  resolveDrop
}: SessionNavigation & { children: ReactNode }) {
  return (
    <Navigation.Provider value={{ source, onOpen, resolveDrop, resolveArchived, onReconnect }}>
      {children}
    </Navigation.Provider>
  )
}

// Resolve at pointer release. The composer under the pointer can belong to an unfocused pane.
const targets = new WeakMap<Element, (id: string) => (() => void) | undefined>()

export function sessionReferenceDrop(element: Element, sessionId: string) {
  const target = element.closest('[data-slot="composer"]')
  if (!target?.isConnected || target.closest('[aria-hidden="true"], [inert]')) return
  return targets.get(target)?.(sessionId)
}

export function useSessionReferences(
  value: string,
  change: (value: string) => void,
  enabled?: boolean,
  accepts?: () => boolean
) {
  const owner = useRef<HTMLDivElement>(null)
  const navigation = useContext(Navigation)
  const { text, ids } = enabled ? splitSessionReferences(value) : { text: value, ids: [] }
  useLayoutEffect(() => {
    const element = owner.current
    if (!element || !enabled || !accepts || !navigation) return
    targets.set(element, (key) => {
      const id = navigation.resolveDrop ? navigation.resolveDrop(key) : key
      if (!id || !accepts() || !navigation.source.read().sessions.some((session) => session.id === id)) return
      return () => {
        if (!ids.includes(id)) change(withSessionReferences(text, [...ids, id]))
      }
    })
    return () => {
      targets.delete(element)
    }
  })
  return {
    owner,
    ids,
    draft: text,
    onDraftChange: ids.length ? (next: string) => change(withSessionReferences(next, ids)) : change,
    remove: (index: number) =>
      change(
        withSessionReferences(
          text,
          ids.filter((_, i) => i !== index)
        )
      )
  }
}

function SessionLink({ id, navigation, remove }: { id: string; navigation: SessionNavigation; remove?: () => void }) {
  const { source, onOpen, resolveArchived, onReconnect } = navigation
  const active = useSyncExternalStore(
    source.subscribe,
    () => source.read().sessions.find((row) => row.id === id)?.title
  )
  const [saved, setSaved] = useState<{ source: SessionNavigation['source']; id: string; title?: string }>()
  useEffect(() => {
    if (active !== undefined || !resolveArchived) {
      setSaved(undefined)
      return
    }
    let request: AbortController
    const load = () => {
      request?.abort()
      request = new AbortController()
      const { signal } = request
      void resolveArchived(id, signal)
        .catch(() => undefined)
        .then((title) => {
          if (!signal.aborted) setSaved({ source, id, title })
        })
    }
    load()
    const stop = onReconnect?.(load)
    return () => {
      request.abort()
      stop?.()
    }
  }, [source, id, active, resolveArchived, onReconnect])
  const archived = saved?.source === source && saved.id === id ? saved : undefined
  const title = active ?? archived?.title
  const label = title ?? (resolveArchived && !archived ? 'Loading session…' : `Unavailable session (${id})`)
  return (
    <li className="flex max-w-full min-w-0 items-center rounded-md bg-accent text-accent-foreground">
      <Button
        variant="ghost"
        size="xs"
        className="min-w-0 shrink hover:underline"
        disabled={title === undefined}
        aria-label={title === undefined ? label : `Open session ${label}`}
        onClick={() => onOpen(id, active === undefined)}
      >
        <ChatIcon aria-hidden="true" />
        <span className="truncate">{label}</span>
      </Button>
      {remove && (
        <IconButton
          size="xs"
          label={`Remove session reference ${label}`}
          tooltip="Remove"
          onMouseDown={(event) => event.preventDefault()}
          onClick={remove}
        >
          <XIcon />
        </IconButton>
      )}
    </li>
  )
}

export function SessionReferences({ ids, onRemove }: { ids: string[]; onRemove?: (index: number) => void }) {
  const navigation = useContext(Navigation)
  if (!ids.length) return null
  if (!navigation) return <span>{withSessionReferences('', ids)}</span>
  return (
    <ul className="flex min-w-0 flex-wrap gap-1.5 py-1" aria-label="Session references">
      {ids.map((id, index) => (
        <SessionLink
          key={`${index}:${id}`}
          id={id}
          navigation={navigation}
          remove={onRemove && (() => onRemove(index))}
        />
      ))}
    </ul>
  )
}

import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { GlobeIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { RowButton } from '@/components/ui/row-button'
import { ResourceIcon } from './extension-artwork'
import type { ExtensionSources, RegistryListing, SkillListing } from './extension-view'
import { listed, type NewServer } from './server-listing'
import { serverDirectory } from './server-directory'

type Found<T> = { state: 'loading' } | { state: 'failed'; message: string } | { state: 'done'; value: T }

/** One request the user starts. A later one replaces its answer. */
function useAsked<T>() {
  const [found, set] = useState<Found<T>>()
  const latest = useRef(0)
  return {
    found,
    async ask(load: () => Promise<T>) {
      const current = ++latest.current
      set({ state: 'loading' })
      try {
        const value = await load()
        if (current === latest.current) set({ state: 'done', value })
      } catch (e) {
        if (current === latest.current) set({ state: 'failed', message: e instanceof Error ? e.message : String(e) })
      }
    }
  }
}

/** `owner/name` or a GitHub link. A single word stays a search. */
export function repositoryName(text: string) {
  const value = text.trim()
  const link = value.startsWith('https://github.com/')
  const path = link ? value.slice('https://github.com/'.length) : value
  return /^[\w.-]+\/[\w.-]+(\/tree\/[\w./-]+)?\/?$/.test(path) && (link || !path.includes(':')) ? value : undefined
}

function Failure({ message }: { message: string }) {
  return (
    <p role="alert" className="text-row text-destructive">
      {message}
    </p>
  )
}

type RegistryResult = Awaited<ReturnType<ExtensionSources['searchRegistry']>>

/** Held above the results, so reviewing one and going back asks nothing again. */
export function useRegistry() {
  const [query, search] = useState('')
  const asked = useAsked<RegistryResult>()
  return {
    query,
    found: asked.found,
    ask: (text: string, sources: ExtensionSources) => {
      search(text)
      return asked.ask(() => sources.searchRegistry(text))
    }
  }
}

/** Results take the focus their search button had. */
function ResultsHeading({ children }: { children: string }) {
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => heading.current?.focus({ preventScroll: true }), [])
  return (
    <h2 ref={heading} tabIndex={-1} className="text-reading font-medium">
      {children}
    </h2>
  )
}

function SearchButton({
  loading,
  label,
  busy,
  ask
}: {
  loading: boolean
  label: string
  busy: string
  ask: () => void
}) {
  return (
    <Button variant="outline" aria-disabled={loading} onClick={() => !loading && ask()}>
      {loading ? <PendingIcon /> : <GlobeIcon />}
      <span role="status">{loading ? busy : label}</span>
    </Button>
  )
}

export function RegistrySearch({
  query,
  registry,
  sources,
  select
}: {
  query: string
  registry: ReturnType<typeof useRegistry>
  sources: ExtensionSources
  select: (server: NewServer) => void
}) {
  // An answer never belongs to other text.
  const found = registry.query === query ? registry.found : undefined
  if (!found || found.state !== 'done')
    return (
      <div className="space-y-2">
        <SearchButton
          loading={found?.state === 'loading'}
          label="Search the MCP Registry"
          busy="Searching the MCP Registry…"
          ask={() => void registry.ask(query, sources)}
        />
        {found?.state === 'failed' && <Failure message={found.message} />}
      </div>
    )
  const { servers, unsupported } = found.value
  return (
    <section aria-label="MCP Registry" className="min-w-0 space-y-2">
      <ResultsHeading>MCP Registry</ResultsHeading>
      <p role="status" className="text-row text-muted-foreground">
        {servers.length
          ? 'Not reviewed by ByteBite. Check the publisher before you add one.'
          : 'No server to add from here.'}
      </p>
      <div className="max-h-80 overflow-y-auto">
        {servers.map((server) => (
          <RegistryRow key={server.publisher + server.url} server={server} select={select} />
        ))}
      </div>
      {unsupported > 0 && (
        <p className="text-row text-muted-foreground">
          {unsupported === 1 ? '1 result needs' : unsupported + ' results need'} a key or a local command. Set that up
          in the harness.
        </p>
      )}
    </section>
  )
}

function RegistryRow({ server, select }: { server: RegistryListing; select: (server: NewServer) => void }) {
  const item = { name: server.name, kind: 'MCP server' as const, artwork: null }
  const known = serverDirectory.find((entry) => entry.source === server.url)
  return (
    <RowButton
      aria-label={'Set up ' + server.name + ' from ' + server.publisher}
      className="min-h-14 gap-3 px-2"
      onClick={() =>
        select(
          known
            ? listed(known)
            : {
                ...item,
                description: server.description,
                publisher: server.publisher,
                input: {
                  name: server.name
                    .replace(/[^a-zA-Z0-9_-]+/g, '-')
                    .replace(/^-|-$/g, '')
                    .slice(0, 40),
                  url: server.url
                }
              }
        )
      }
    >
      <ResourceIcon item={item} />
      <span className="flex min-w-0 flex-col text-row">
        <span className="flex min-w-0 gap-2">
          <span className="truncate font-medium">{server.name}</span>
          <span className="max-w-1/2 shrink-0 break-all">{server.publisher}</span>
        </span>
        <span className="truncate text-muted-foreground">{server.description}</span>
      </span>
    </RowButton>
  )
}

export function RepositorySkills({
  repository,
  sources,
  added
}: {
  repository: string
  sources: ExtensionSources
  added: (folder: string) => void
}) {
  const { found, ask } = useAsked<Awaited<ReturnType<ExtensionSources['findSkills']>>>()
  const [adding, wait] = useState<string>()
  const [error, fail] = useState('')
  const add = async (source: { repository: string; commit: string }, skill: SkillListing) => {
    wait(skill.path)
    fail('')
    try {
      added(await sources.addSkill(source.repository, source.commit, skill.path))
    } catch (e) {
      fail(e instanceof Error ? e.message : String(e))
    }
    wait(undefined)
  }
  if (!found || found.state !== 'done')
    return (
      <div className="space-y-2">
        <SearchButton
          loading={found?.state === 'loading'}
          label="Find Skills on GitHub"
          busy="Finding Skills…"
          ask={() => void ask(() => sources.findSkills(repository))}
        />
        {found?.state === 'failed' && <Failure message={found.message} />}
      </div>
    )
  const source = found.value
  return (
    <section aria-label="Skills on GitHub" className="min-w-0 space-y-2 text-row">
      <ResultsHeading>Skills on GitHub</ResultsHeading>
      <p role="status" className="text-muted-foreground">
        {source.skills.length
          ? source.repository + ' at ' + source.commit.slice(0, 7) + '. Added Skills start turned off.'
          : 'No Skill found in ' + source.repository + '.'}
      </p>
      {source.skills.length > 0 && (
        <p className="text-status-warning-text">Only add a Skill you trust. It can include scripts.</p>
      )}
      {error && <Failure message={error} />}
      <div className="max-h-80 overflow-y-auto">
        {source.skills.map((skill) => (
          <div key={skill.path} className="flex min-h-14 items-center gap-3 border-b px-2 last:border-b-0">
            <ResourceIcon item={{ name: skill.name, kind: 'Skill' }} />
            <span className="mr-auto flex min-w-0 flex-col">
              <span className="truncate font-medium">{skill.name}</span>
              <span className="truncate text-muted-foreground">{skill.path || source.repository}</span>
            </span>
            <Button
              size="sm"
              variant="outline"
              disabled={!!adding}
              aria-label={'Add ' + skill.name}
              onClick={() => void add(source, skill)}
            >
              {adding === skill.path ? 'Adding…' : 'Add'}
            </Button>
          </div>
        ))}
      </div>
    </section>
  )
}

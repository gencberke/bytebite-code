// GEN-386 proposal: add a product once, choose its harnesses, or let an agent propose it.
// The running app does not import this module.
import { useState } from 'react'
import { AppShell } from '@/components/app-shell/app-shell'
import { NavigationButtons } from '@/components/app-shell/navigation-buttons'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { SidebarSearchButton } from '@/components/app-shell/sidebar-search-button'
import { SidebarViewToggle } from '@/components/app-shell/sidebar-view-toggle'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { Button } from '@/components/ui/button'
import { ArrowLeftIcon, ComposeEditSquareIcon, GlobeIcon, GridIcon, PluginIcon, PlusIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { ResourceIcon } from './extension-artwork'
import { Directory, matches, type Collection } from './extension-directory'
import { allExtensions, InstalledList, LibraryFilters, LibraryHeader, type ExtensionRow } from './extension-library'
import { available, ReviewUpdateDemo, UpdatesDemo } from './extension-updates-demo'
import { folders, profiles, type ExtensionSample } from './extension-samples'
import { SharedAddDialog } from './shared-add-dialog'
import { SharedAgentDemo, type AgentStep } from './shared-agent-demo'
import { Publisher } from './shared-harnesses'
import { useSharedInstalls } from './shared-install-state'
import { SharedProductDetail } from './shared-product-detail'
import {
  catalog,
  elevenLabs,
  hyperFrames,
  initialInstalls,
  linear,
  list,
  localSkill,
  marks,
  productCollections,
  profileName,
  registryResults,
  type Install,
  type Product,
  type ProposedChange
} from './shared-samples'

type Section = 'Discover' | 'Installed' | 'Updates'
type Start = 'discover' | 'search' | 'add' | 'link' | 'result' | 'installed' | 'detail' | AgentStep
const byAgent: Install = {
  access: { codex: 'ready', claude: 'signIn', antigravity: 'off', opencode: 'failed' },
  exceptions: { 'ledger-api': [] },
  automatic: true,
  addedBy: { agent: 'Codex', session: 'Launch video voiceover' }
}

function ProductRow({ product, installed, open }: { product: Product; installed: boolean; open: () => void }) {
  return (
    <div className="border-b last:border-b-0">
      <RowButton className="min-h-18 gap-3 px-2" onClick={open}>
        <ResourceIcon item={product} />
        <span className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="truncate font-medium">{product.name}</span>
          <span className="truncate text-muted-foreground">{product.description}</span>
        </span>
        <span className="flex max-w-60 min-w-0 flex-col items-end @max-lg/panel:hidden">
          <Publisher product={product} />
          <span className="text-xs text-muted-foreground">{installed ? 'Installed' : product.kind}</span>
        </span>
      </RowButton>
    </div>
  )
}

export function SharedExtensionsDemo({ start = 'discover', narrow = false }: { start?: Start; narrow?: boolean }) {
  const agentStart =
    start === 'draft' ||
    start === 'proposal' ||
    start === 'added' ||
    start === 'declined' ||
    start === 'change' ||
    start === 'changed'
  const [collapsed, collapse] = useState(narrow)
  const [page, visit] = useState<'extensions' | 'chat'>(agentStart ? 'chat' : 'extensions')
  const [step, go] = useState<AgentStep>(agentStart ? start : 'draft')
  const [request, prepare] = useState(start === 'draft' ? 'Find and set up an extension that can ' : '')
  const [asks, count] = useState(0)
  const [change, propose] = useState<ProposedChange | undefined>(
    start === 'change' || start === 'changed' ? { product: linear, kind: 'project' } : undefined
  )
  const [section, show] = useState<Section>(start === 'installed' || start === 'detail' ? 'Installed' : 'Discover')
  const [query, search] = useState(start === 'search' ? 'elevenlabs' : '')
  const [registry, searchRegistry] = useState('')
  const [collection, browse] = useState<Collection<Product>>()
  const [filter, setFilter] = useState(allExtensions)
  const [adding, add] = useState<{ product?: Product; text?: string } | undefined>(
    start === 'add'
      ? { product: hyperFrames }
      : start === 'result'
        ? { product: elevenLabs }
        : start === 'link'
          ? { text: 'https://github.com/northstar/video-skills' }
          : undefined
  )
  const [selected, select] = useState<Product | undefined>(start === 'detail' ? elevenLabs : undefined)
  const [custom, keep] = useState<Product[]>([])
  const [updating, review] = useState<ExtensionSample>()
  const [updated, record] = useState(new Set<string>())
  const [checked, check] = useState(false)
  const state = useSharedInstalls(
    start === 'installed' || start === 'detail' || start === 'result' || start === 'added'
      ? { elevenlabs: byAgent, ...initialInstalls }
      : initialInstalls
  )
  const products = [...catalog, ...registryResults, localSkill, ...custom]
  const installed = products.filter((product) => state.installs[product.id])
  const open = (product: Product) => {
    if (!products.some((known) => known.id === product.id)) keep([...custom, product])
    add(undefined)
    show('Installed')
    select(product)
    visit('extensions')
  }
  const choose = (product: Product) => (state.installs[product.id] ? open(product) : add({ product }))
  const ask = (text: string, next?: ProposedChange) => {
    propose(next)
    add(undefined)
    prepare(text)
    count(asks + 1)
    go('draft')
    visit('chat')
  }
  const wanted = (text: string) =>
    text.trim() ? 'Find and set up ' + text.trim() + '.' : 'Find and set up an extension that can '
  const back = () => {
    if (page === 'chat') visit('extensions')
    else if (selected) select(undefined)
    else browse(undefined)
  }
  const results = query.trim() ? catalog.filter((item) => matches(item, query, '')) : []
  const extra = registry && registry === query ? registryResults : []
  const install = selected && state.installs[selected.id]
  const rows = installed.flatMap<ExtensionRow>((product) => {
    const { access, project, addedBy, exceptions } = state.installs[product.id]!
    const on = marks.filter((mark) =>
      filter.project && exceptions[filter.project]
        ? exceptions[filter.project]!.includes(mark)
        : access[mark] && access[mark] !== 'off'
    )
    if (
      !matches(product, filter.query, filter.kind) ||
      (filter.harness && !on.some((mark) => mark === filter.harness)) ||
      (filter.project && project && project !== filter.project)
    )
      return []
    const need = (status: string) => on.filter((mark) => access[mark] === status).map(profileName)
    const [signIn, failed] = [need('signIn'), need('failed')]
    return [
      {
        ...product,
        providers: profiles.filter((p) => on.includes(p.mark)),
        summary: on.length ? 'On in ' + list(on.map(profileName)) : 'Off everywhere',
        hint: [
          failed.length && 'Could not set up ' + list(failed),
          signIn.length && 'Sign in for ' + list(signIn),
          project && 'Only in ' + project,
          addedBy && 'Added by ' + addedBy.agent
        ]
          .filter(Boolean)
          .join(' · '),
        open: () => select(product)
      }
    ]
  })
  const sidebar = (
    <SidebarContent
      actions={<SidebarSearchButton />}
      filter={<SidebarViewToggle view="projects" onViewChange={() => {}} />}
      nav={
        <>
          <SidebarNavButton
            icon={ComposeEditSquareIcon}
            label="New session"
            shortcut="new-session"
            current={page === 'chat' && step === 'draft'}
            onSelect={() => ask('')}
          />
          <SidebarNavButton icon={GridIcon} label="Dashboard" shortcut="dashboard" onSelect={() => {}} />
          <SidebarNavButton
            icon={PluginIcon}
            label="Extensions"
            current={page === 'extensions'}
            onSelect={() => visit('extensions')}
          />
        </>
      }
    >
      <ProjectViewSample withCurrent={false} />
    </SidebarContent>
  )
  return (
    <div className="relative flex h-216 max-h-full overflow-hidden">
      <AppShell
        className="min-w-0 flex-1"
        sidebarCollapsed={collapsed}
        onSidebarCollapsedChange={collapse}
        sidebar={sidebar}
        statusBar={<StatusBarDemo />}
        navigation={
          <NavigationButtons
            canGoBack={page === 'chat' || !!selected || !!collection}
            canGoForward={false}
            onBack={back}
            onForward={() => {}}
          />
        }
      >
        {page === 'chat' ? (
          <SharedAgentDemo key={asks} step={step} go={go} request={request} change={change} state={state} view={open} />
        ) : (
          <div className="min-h-0 flex-1 overflow-y-auto text-row">
            {selected && install ? (
              <div className="mx-auto max-w-196 space-y-6 px-8 pt-8 pb-16 @max-md/panel:px-4">
                <Button variant="ghost" size="sm" className="-ml-2 text-muted-foreground" onClick={back}>
                  <ArrowLeftIcon />
                  {section}
                </Button>
                <SharedProductDetail
                  product={selected}
                  install={install}
                  state={state}
                  ask={(text, kind) => ask(text, { product: selected, kind })}
                  removed={() => select(undefined)}
                />
              </div>
            ) : (
              <div className="mx-auto flex max-w-248 flex-col gap-6 px-16 pt-12 pb-16 @max-4xl/panel:px-8 @max-xl/panel:px-4 @max-xl/panel:pt-6">
                <LibraryHeader
                  installed={section === 'Installed'}
                  query={section === 'Installed' ? filter.query : query}
                  search={
                    section === 'Updates'
                      ? undefined
                      : section === 'Installed'
                        ? (text) => setFilter({ ...filter, query: text })
                        : search
                  }
                >
                  <Button className="rounded-full" onClick={() => add({})}>
                    <PlusIcon />
                    Add
                  </Button>
                </LibraryHeader>
                <nav aria-label="Extensions" className="-mx-1 flex flex-wrap items-center gap-1">
                  {(['Discover', 'Installed', 'Updates'] as const).map((name) => (
                    <Button
                      key={name}
                      variant="ghost"
                      aria-pressed={section === name}
                      className={cn('rounded-full', section !== name && 'font-normal text-muted-foreground')}
                      onClick={() => {
                        show(name)
                        browse(undefined)
                      }}
                    >
                      {name}
                      {name !== 'Discover' && (
                        <span className="font-normal tabular-nums text-muted-foreground">
                          {name === 'Installed' ? installed.length : available.length - updated.size}
                        </span>
                      )}
                    </Button>
                  ))}
                </nav>
                {section === 'Updates' ? (
                  <UpdatesDemo review={review} updated={updated} checked={checked} check={() => check(true)} />
                ) : section === 'Installed' ? (
                  <div className="space-y-4">
                    <LibraryFilters
                      value={filter}
                      change={setFilter}
                      projects={folders.map((name) => ({ id: name, name }))}
                      harnesses={profiles.map((p) => ({ id: p.mark, name: p.name, provider: p }))}
                    />
                    {rows.length ? (
                      <InstalledList rows={rows} />
                    ) : (
                      <p role="status" className="py-16 text-center text-muted-foreground">
                        No matching installed extensions
                      </p>
                    )}
                    <div className="surface-inset flex flex-wrap items-center gap-x-4 gap-y-3 p-4">
                      <div className="min-w-0 flex-1 basis-60">
                        <p className="font-medium">Want to change your setup?</p>
                        <p className="text-muted-foreground">
                          Tell an agent, such as “Turn off Linear in ledger-api”. You approve each change.
                        </p>
                      </div>
                      <Button
                        variant="outline"
                        onClick={() =>
                          ask('Change my extensions: ', { product: installed[0] ?? linear, kind: 'project' })
                        }
                      >
                        Ask an agent
                      </Button>
                    </div>
                  </div>
                ) : query.trim() ? (
                  <div className="space-y-6">
                    {results.length > 0 ? (
                      <div>
                        {results.map((product) => (
                          <ProductRow
                            key={product.id}
                            product={product}
                            installed={!!state.installs[product.id]}
                            open={() => choose(product)}
                          />
                        ))}
                      </div>
                    ) : (
                      <p role="status" className="text-muted-foreground">
                        No reviewed extension matches “{query.trim()}”.
                      </p>
                    )}
                    {extra.length > 0 && (
                      <section className="space-y-1">
                        <h2 className="text-reading font-medium">MCP Registry</h2>
                        <p className="text-muted-foreground">Anyone can publish here. Check the publisher first.</p>
                        {extra.map((product) => (
                          <ProductRow
                            key={product.id}
                            product={product}
                            installed={!!state.installs[product.id]}
                            open={() => choose(product)}
                          />
                        ))}
                      </section>
                    )}
                    <div className="flex flex-wrap gap-2">
                      {!extra.length && (
                        <Button variant="outline" onClick={() => searchRegistry(query)}>
                          <GlobeIcon />
                          Search the MCP Registry
                        </Button>
                      )}
                      <Button variant="ghost" onClick={() => ask(wanted(query))}>
                        {results.length ? 'Ask an agent to set it up' : 'Ask an agent to find it'}
                      </Button>
                    </div>
                  </div>
                ) : (
                  <>
                    {collection && (
                      <Button variant="ghost" size="sm" className="self-start" onClick={back}>
                        <ArrowLeftIcon />
                        All extensions
                      </Button>
                    )}
                    <Directory
                      collections={productCollections}
                      offerings={catalog}
                      items={installed}
                      query=""
                      kind=""
                      clear={() => browse(undefined)}
                      open={choose}
                      install={choose}
                      collection={collection}
                      selectCollection={browse}
                    />
                    <div className="surface-inset flex flex-wrap items-center gap-x-4 gap-y-3 p-4">
                      <div className="min-w-0 flex-1 basis-60">
                        <p className="font-medium">Not sure what you need?</p>
                        <p className="text-muted-foreground">
                          Describe the task. An agent can find an extension and ask before adding it.
                        </p>
                      </div>
                      <Button variant="outline" onClick={() => ask(wanted(''))}>
                        Ask an agent
                      </Button>
                    </div>
                  </>
                )}
              </div>
            )}
          </div>
        )}
      </AppShell>
      {adding && (
        <SharedAddDialog
          start={adding.product}
          initial={adding.text}
          results={start === 'result' && adding.product === elevenLabs}
          state={state}
          close={() => add(undefined)}
          open={open}
          ask={(text) => ask(wanted(text))}
          added={(product) => {
            if (!products.some((known) => known.id === product.id)) keep([...custom, product])
          }}
        />
      )}
      {updating && (
        <ReviewUpdateDemo
          item={updating}
          close={() => review(undefined)}
          apply={() => {
            record(new Set(updated).add(updating.name))
            review(undefined)
          }}
        />
      )}
    </div>
  )
}

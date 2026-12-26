// GEN-386 concept preview. The running app does not import this module.
import { useState, useRef, useLayoutEffect } from 'react'
import { DashboardStudy } from '@/components/dashboard/dashboard-demo'
import { AppShell } from '@/components/app-shell/app-shell'
import { NavigationButtons } from '@/components/app-shell/navigation-buttons'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { SidebarSearchButton } from '@/components/app-shell/sidebar-search-button'
import { SidebarViewToggle, type SidebarView } from '@/components/app-shell/sidebar-view-toggle'
import { ActivityByAttentionSample, ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { Button } from '@/components/ui/button'
import { ArrowLeftIcon, ComposeEditSquareIcon, GridIcon, PluginIcon, SearchIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/class-names'
import { useAccessDemo } from './extension-access-demo'
import { Configuration } from './extension-configuration-demo'
import { AddMenu, InstallDemo, type InstallTarget } from './extension-install-demo'
import { Discover, Installed, KindChoice } from './extension-library-demo'
import {
  inventory,
  profiles,
  releases,
  developerTools,
  type Collection,
  type ExtensionSample
} from './extension-samples'
import { ExtensionSlashDemo } from './extension-slash-demo'
import { available, ReviewUpdateDemo, UpdatesDemo } from './extension-updates-demo'

type Section = 'Discover' | 'Installed' | 'Updates'
type Sample = 'discover' | 'installed' | 'updates' | 'configuration' | 'review' | 'install' | 'slash'
export function ExtensionsDemo({ start = 'discover', narrow = false }: { start?: Sample; narrow?: boolean }) {
  const [collapsed, collapse] = useState(narrow)
  const [view, setView] = useState<SidebarView>('projects')
  const [route, navigate] = useState<'workspace' | 'dashboard' | 'chat'>(start === 'slash' ? 'chat' : 'workspace')
  const page = route === 'workspace'
  const [returnTo, setReturnTo] = useState<'dashboard' | 'chat'>('chat')
  const leave = (destination: 'dashboard' | 'chat') => {
    setReturnTo(destination)
    navigate(destination)
  }
  const show = () => navigate('workspace')
  const [section, go] = useState<Section>(
    start === 'updates' || start === 'review'
      ? 'Updates'
      : start === 'installed' || start === 'configuration'
        ? 'Installed'
        : 'Discover'
  )
  const [items, list] = useState(inventory)
  const [collection, selectCollection] = useState<Collection>()
  const [selected, select] = useState<ExtensionSample | undefined>(
    start === 'configuration' ? inventory.find((item) => item.name === 'Linear') : undefined
  )
  const [installing, install] = useState<InstallTarget | undefined>(start === 'install' ? developerTools[0] : undefined)
  const [reviewing, review] = useState<ExtensionSample | undefined>(start === 'review' ? releases : undefined)
  const [updated, record] = useState(new Set<string>())
  const [checked, check] = useState(false)
  const [values, save] = useState<Record<string, string | boolean>>({})
  const access = useAccessDemo()
  const installed = items.filter((item) => !item.projectOnly || access.project === 'ledger-api')
  const [filters, filter] = useState({ Discover: { query: '', kind: '' }, Installed: { query: '', kind: '' } })
  const searchArea = section === 'Installed' ? 'Installed' : 'Discover'
  const { query, kind } = filters[searchArea]
  const changeFilters = (query: string, kind: string) => filter({ ...filters, [searchArea]: { query, kind } })
  const scroll = useRef<HTMLDivElement>(null)
  const previous = useRef<{ element: HTMLElement | null; offset: number }>({ element: null, offset: 0 })
  const backButton = useRef<HTMLButtonElement>(null)
  const open = (item: ExtensionSample) => {
    previous.current = {
      element: document.activeElement instanceof HTMLElement ? document.activeElement : null,
      offset: scroll.current?.scrollTop ?? 0
    }
    select(item)
  }
  useLayoutEffect(() => {
    if (selected) backButton.current?.focus({ preventScroll: true })
    else if (scroll.current && previous.current.element) {
      scroll.current.scrollTop = previous.current.offset
      previous.current.element.focus({ preventScroll: true })
      previous.current.element = null
    }
  }, [selected])
  const switchSection = (next: Section) => {
    go(next)
    selectCollection(undefined)
    scroll.current?.scrollTo(0, 0)
  }
  const back = () => {
    if (selected) select(undefined)
    else if (collection) selectCollection(undefined)
    else leave(returnTo)
  }
  const shared = {
    items,
    kind,
    query,
    open,
    clear: () => {
      changeFilters('', '')
      selectCollection(undefined)
    }
  }
  const sidebar = (
    <SidebarContent
      actions={
        <>
          <SidebarViewToggle view={view} onViewChange={setView} />
          <SidebarSearchButton />
        </>
      }
      nav={
        <>
          <SidebarNavButton
            icon={ComposeEditSquareIcon}
            label="New session"
            shortcut="new-session"
            current={route === 'chat'}
            onSelect={() => leave('chat')}
          />
          <SidebarNavButton
            icon={GridIcon}
            label="Dashboard"
            shortcut="dashboard"
            current={route === 'dashboard'}
            onSelect={() => leave('dashboard')}
          />
          <SidebarNavButton icon={PluginIcon} label="Extensions" current={page} onSelect={show} />
        </>
      }
    >
      {view === 'projects' ? <ProjectViewSample withCurrent={false} /> : <ActivityByAttentionSample />}
    </SidebarContent>
  )
  const content = (
    <div
      className={cn('relative flex min-h-0 flex-1 flex-col text-row', !page && 'hidden')}
      onKeyDown={(event) => {
        if (
          event.key === 'Escape' &&
          !event.defaultPrevented &&
          event.currentTarget.contains(event.target as Node) &&
          !installing &&
          !reviewing &&
          !access.confirmation &&
          !(event.target instanceof HTMLInputElement) &&
          (selected || collection)
        ) {
          event.preventDefault()
          back()
        }
      }}
    >
      <div ref={scroll} className={cn('min-h-0 flex-1 overflow-y-auto', selected && 'hidden')}>
        <div className="mx-auto flex max-w-248 flex-col gap-6 px-16 pt-12 pb-16 @max-4xl/panel:px-8 @max-xl/panel:px-4 @max-xl/panel:pt-6">
          <header data-tauri-drag-region className="flex flex-wrap items-center gap-3">
            <h1 className="mr-auto text-title">Extensions</h1>
            {section !== 'Updates' && (
              <div className="relative w-60 max-w-full @max-xl/panel:order-last @max-xl/panel:w-full">
                <SearchIcon className="pointer-events-none absolute top-1/2 left-2 size-4 -translate-y-1/2 text-muted-foreground" />
                <Input
                  className="rounded-full pl-8"
                  aria-label="Search extensions"
                  type="search"
                  placeholder={section === 'Installed' ? 'Search installed' : 'Search extensions'}
                  value={query}
                  onChange={(e) => changeFilters(e.currentTarget.value, kind)}
                />
              </div>
            )}
            <AddMenu start={install} />
          </header>
          <nav aria-label="Extensions" className="-mx-1 flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1">
              {(['Discover', 'Installed', 'Updates'] as const).map((name) => (
                <Button
                  key={name}
                  variant="ghost"
                  aria-pressed={section === name}
                  onClick={() => switchSection(name)}
                  className={cn('rounded-full', section !== name && 'font-normal text-muted-foreground')}
                >
                  {name}
                  {name !== 'Discover' && (
                    <span className="font-normal tabular-nums text-muted-foreground">
                      {name === 'Updates' ? available.length - updated.size : installed.length}
                    </span>
                  )}
                </Button>
              ))}
            </div>
            {section !== 'Updates' && <KindChoice kind={kind} setKind={(value) => changeFilters(query, value)} />}
          </nav>
          {section === 'Discover' ? (
            <>
              {collection && (
                <Button className="self-start" size="sm" variant="ghost" onClick={back}>
                  <ArrowLeftIcon />
                  All extensions
                </Button>
              )}
              <Discover {...shared} install={install} collection={collection} selectCollection={selectCollection} />
            </>
          ) : section === 'Installed' ? (
            <Installed {...shared} items={installed} updated={updated} access={access} review={review} />
          ) : (
            <UpdatesDemo review={review} updated={updated} checked={checked} check={() => check(true)} />
          )}
        </div>
      </div>
      {selected && (
        <div className="min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto max-w-196 space-y-6 px-8 pt-8 pb-16 @max-md/panel:px-4">
            <Button ref={backButton} variant="ghost" size="sm" className="-ml-2 text-muted-foreground" onClick={back}>
              <ArrowLeftIcon />
              {section}
            </Button>
            <Configuration
              item={selected}
              access={access}
              installed={items.includes(selected)}
              updated={updated.has(selected.name)}
              install={() => install(selected)}
              review={() => review(selected)}
              values={values}
              save={({ key, value }) => save({ ...values, [key]: value })}
            />
          </div>
        </div>
      )}
      {installing && (
        <InstallDemo
          target={installing}
          access={access}
          items={items}
          cancel={() => install(undefined)}
          finish={(item) => {
            list([item, ...items])
            install(undefined)
            select(undefined)
            previous.current.element = null
            filter({ ...filters, Installed: { query: '', kind: '' } })
            switchSection('Installed')
          }}
        />
      )}
      {access.confirmation}
      {reviewing && (
        <ReviewUpdateDemo
          item={reviewing}
          close={() => review(undefined)}
          apply={() => {
            record(new Set(updated).add(reviewing.name))
            review(undefined)
          }}
        />
      )}
    </div>
  )
  return (
    <div className="relative flex h-216 max-h-full overflow-hidden">
      <AppShell
        className="min-w-0 flex-1"
        sidebarCollapsed={collapsed}
        onSidebarCollapsedChange={collapse}
        sidebar={sidebar}
        statusBar={<StatusBarDemo />}
        navigation={<NavigationButtons canGoBack={page} canGoForward={!page} onBack={back} onForward={show} />}
      >
        {content}
        {route === 'dashboard' && <DashboardStudy />}
        <div className={cn('flex min-h-0 flex-1', route !== 'chat' && 'hidden')}>
          <ExtensionSlashDemo
            active={route === 'chat'}
            manage={(text) => {
              filter({ ...filters, Installed: { query: text, kind: '' } })
              access.choose('ledger-api')
              access.chooseProfile(profiles[0]!)
              select(undefined)
              switchSection('Installed')
              show()
            }}
          />
        </div>
      </AppShell>
    </div>
  )
}

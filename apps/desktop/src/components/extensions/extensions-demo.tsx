// GEN-386 concept preview. The running app does not import this module.
import { useState } from 'react'
import { AppShell } from '@/components/app-shell/app-shell'
import { NavigationButtons } from '@/components/app-shell/navigation-buttons'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { SidebarSearchButton } from '@/components/app-shell/sidebar-search-button'
import { SidebarViewToggle, type SidebarView } from '@/components/app-shell/sidebar-view-toggle'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { sessions } from '@/components/session-list/session-list-samples'
import { ActivityByAttentionSample, ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { IconButton } from '@/components/ui/icon-button'
import { ComposeEditSquareIcon, GridIcon, PluginIcon, XIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { cn } from '@/lib/class-names'
import { useAccessDemo } from './extension-access-demo'
import { ExtensionLibraryDemo } from './extension-library-demo'
import { releases, type ExtensionSample } from './extension-samples'
import { ExtensionSlashDemo } from './extension-slash-demo'
import { available, ReviewUpdateDemo, UpdatesDemo } from './extension-updates-demo'

type Sample = 'library' | 'project' | 'updates' | 'review' | 'slash'
export function ExtensionsDemo({ start = 'library', narrow = false }: { start?: Sample; narrow?: boolean }) {
  const [collapsed, collapse] = useState(narrow)
  const [view, setView] = useState<SidebarView>('projects')
  const [page, show] = useState(start !== 'slash')
  const [closed, close] = useState(false)
  const openTab = () => {
    close(false)
    show(true)
  }
  const [tab, setTab] = useState(start === 'updates' || start === 'review' ? 'updates' : 'installed')
  const [search, filter] = useState('')
  const [reviewing, review] = useState<ExtensionSample | undefined>(start === 'review' ? releases : undefined)
  const [checked, check] = useState(false)
  const [updated, record] = useState(new Set<string>())
  const access = useAccessDemo()
  const session = sessions.idempotency
  const tabs = (
    <div className="flex min-w-0 flex-1 gap-1 text-row">
      <RowButton className="h-control-sm w-56 px-2" current={!page} onClick={() => show(false)}>
        <ProviderMark provider={session.provider} iconClassName="size-4" />
        <span className="truncate">{session.title}</span>
      </RowButton>
      {!closed && (
        <div className={cn('flex h-control-sm w-56 min-w-24 items-center rounded-md pr-1', page && 'bg-accent')}>
          <RowButton className="h-full px-2" onClick={() => show(true)}>
            <PluginIcon className="size-4 shrink-0" />
            <span className="truncate">Extensions</span>
          </RowButton>
          <IconButton
            size="2xs"
            label="Close Extensions"
            onClick={() => {
              close(true)
              show(false)
            }}
          >
            <XIcon />
          </IconButton>
        </div>
      )}
    </div>
  )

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
            onSelect={() => {}}
          />
          <SidebarNavButton icon={GridIcon} label="Dashboard" shortcut="dashboard" onSelect={() => {}} />
          <SidebarNavButton icon={PluginIcon} label="Extensions" current={page} onSelect={openTab} />
        </>
      }
    >
      {view === 'projects' ? <ProjectViewSample withCurrent={false} /> : <ActivityByAttentionSample />}
    </SidebarContent>
  )

  const panel = (
    <div className="mx-auto flex min-h-0 w-full max-w-276 flex-1 flex-col gap-6 px-8 pt-6 text-row @max-3xl/panel:px-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-title">Extensions</h1>
        <ToggleGroup
          type="single"
          value={tab}
          onValueChange={(value) => {
            if (value) setTab(value)
          }}
          aria-label="Extensions view"
        >
          <ToggleGroupItem value="installed">Installed</ToggleGroupItem>
          <ToggleGroupItem value="updates">
            Updates <span className="tabular-nums text-muted-foreground">{available.length - updated.size}</span>
          </ToggleGroupItem>
        </ToggleGroup>
      </div>
      {tab === 'installed' ? (
        <>
          {access.notice && (
            <p role="status" className="text-xs text-secondary-foreground">
              {access.notice}
            </p>
          )}
          <ExtensionLibraryDemo
            grid={start === 'project'}
            search={search}
            onSearch={filter}
            access={access}
            review={review}
            updated={updated}
          />
        </>
      ) : (
        <UpdatesDemo review={review} updated={updated} checked={checked} check={() => check(true)} />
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
    <div className="relative flex h-200 max-h-full overflow-hidden">
      <AppShell
        className="min-w-0 flex-1"
        sidebarCollapsed={collapsed}
        onSidebarCollapsedChange={collapse}
        sidebar={sidebar}
        statusBar={<StatusBarDemo />}
        tabs={tabs}
        navigation={
          <NavigationButtons canGoBack={page} canGoForward={!page} onBack={() => show(false)} onForward={openTab} />
        }
        cover={page ? { tabs, page: panel } : undefined}
      >
        <ExtensionSlashDemo
          active={!page}
          manage={(query) => {
            filter(query)
            setTab('installed')
            access.choose('ledger-api')
            openTab()
          }}
        />
      </AppShell>
    </div>
  )
}

import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { ProviderUpdateIndicator } from './provider-update-indicator'
import { WhatsNew } from './whats-new'
import { installedHistory } from '@/lib/release-notes'
import metadata from '../../../package.json' with { type: 'json' }
import { StatusBar } from './status-bar'
import { StatusBarDemo } from './status-bar-demo'
import {
  apiKeyUsage,
  idleUsage,
  nearLimitUsage,
  sessionRefillUsage,
  updateFailedRun,
  updateFinished,
  updateRunning,
  updatesAvailable,
  updatesIdle,
  updatesWithManual,
  updateStillOutdated
} from './status-bar-samples'
import type { ProviderUpdatesView } from './status-bar-view'
import { updateFailedWithAvailable, updateOutdatedNoCommand } from './status-bar-samples'

// The sidebar's foot at the sidebar's width, with room above it so an open popover or menu fits.
function Frame({ children, tall }: { children: ReactNode; tall?: boolean }) {
  return (
    <div
      className={cn(
        'flex overflow-hidden rounded-md border bg-sidebar text-sidebar-foreground',
        tall ? 'h-150' : 'h-96'
      )}
    >
      <div className="flex w-80 flex-col justify-end">{children}</div>
    </div>
  )
}

// Planned (GEN-44, M2): resource usage and Keep awake. The app's bar does not show them yet.

/** An agent is working, so Agent mode keeps the computer awake: the cup carries its dot. */
export const working = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo planned />
    </Frame>
  )
})

export const idle = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo planned resources={idleUsage} workingCount={0} />
    </Frame>
  )
})

/** The provider usage readout's popover, as the app's bar shows it (usage limits). */
export const usageOpen = defineFixture({
  width: 800,
  render: () => (
    <Frame tall>
      <StatusBarDemo usageOpen />
    </Frame>
  )
})

export const beforeRefill = defineFixture({
  width: 800,
  render: () => (
    <Frame tall>
      <StatusBarDemo usage={sessionRefillUsage(false)} usageOpen />
    </Frame>
  )
})

export const afterRefill = defineFixture({
  width: 800,
  render: () => (
    <Frame tall>
      <StatusBarDemo usage={sessionRefillUsage(true)} usageOpen />
    </Frame>
  )
})

export const nearLimit = defineFixture({
  width: 800,
  render: () => (
    <Frame tall>
      <StatusBarDemo usage={nearLimitUsage} usageOpen />
    </Frame>
  )
})

export const resourcesOpen = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo planned resourcesOpen />
    </Frame>
  )
})

export const keepAwakeOpen = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo planned initialMode="on" keepAwakeOpen />
    </Frame>
  )
})

// Provider updates (GEN-137). The persistent trigger and manual release checks await owner review.
function Updates({ updates, preview = false }: { updates: ProviderUpdatesView; preview?: boolean }) {
  return (
    <Frame tall>
      <StatusBar
        onOpenSettings={() => undefined}
        leading={
          <ProviderUpdateIndicator
            appUpdate={
              preview
                ? {
                    version: '0.2.21',
                    history: [{ version: '0.2.21', notes: '### Archive\n- Set separate archive and deletion timers.' }],
                    notes: '### Updates\n- Check for new versions from the status bar.',
                    latest: '0.2.22',
                    channel: 'beta',
                    phase: 'available',
                    refresh: () => undefined,
                    select: () => undefined,
                    install: () => undefined
                  }
                : undefined
            }
            updates={updates}
            onRefresh={() => undefined}
            onUpdate={() => undefined}
            onRetry={() => undefined}
            onDismiss={() => undefined}
            onOpenSettings={() => undefined}
            defaultOpen
          />
        }
      />
    </Frame>
  )
}

export const releaseHistory = defineFixture({
  width: 800,
  render: () => (
    <WhatsNew
      app={{
        version: metadata.version,
        history: installedHistory(
          import.meta.glob<string>('../../../releases/*.md', { query: '?raw', import: 'default', eager: true }),
          metadata.version
        )
      }}
      defaultOpen
    />
  )
})

export const appUpdateAvailable = defineFixture({
  width: 800,
  render: () => <Updates preview updates={updatesAvailable} />
})

export const updateIdle = defineFixture({ width: 800, render: () => <Updates updates={updatesIdle} /> })

export const updateChecksOff = defineFixture({
  width: 800,
  render: () => <Updates updates={{ entries: [], checksEnabled: false }} />
})

export const updateChecking = defineFixture({
  width: 800,
  render: () => <Updates updates={{ entries: [], checkState: 'checking' }} />
})

export const updateCurrent = defineFixture({
  width: 800,
  render: () => <Updates updates={{ entries: [], checkState: 'current' }} />
})

export const updateCheckUnavailable = defineFixture({
  width: 800,
  render: () => <Updates updates={{ entries: [], checkState: 'unavailable' }} />
})

/** Both providers have a newer version. Update all names its targets in the note. */
export const updateAvailable = defineFixture({ width: 800, render: () => <Updates updates={updatesAvailable} /> })

/** Claude Code's install is not one ByteBite Code can update, so it offers the command to copy. */
export const updateAvailableManual = defineFixture({
  width: 800,
  render: () => <Updates updates={updatesWithManual} />
})

/** The installer runs; its latest line is the progress. New messages to Codex wait. */
export const updating = defineFixture({ width: 800, render: () => <Updates updates={updateRunning} /> })

/** Shown briefly after the update, then the trigger returns to its resting state. */
export const updated = defineFixture({ width: 800, render: () => <Updates updates={updateFinished} /> })

/** The installer failed; its last output and the manual command stay readable. */
export const updateFailed = defineFixture({ width: 800, render: () => <Updates updates={updateFailedRun} /> })

/** The installer finished but the provider still reports the old version. */
export const stillOutdated = defineFixture({ width: 800, render: () => <Updates updates={updateStillOutdated} /> })

/** One provider failed while another can still be updated; both actions stay. */
export const updateFailedAndAvailable = defineFixture({
  width: 800,
  render: () => <Updates updates={updateFailedWithAvailable} />
})

/** The installer exited successfully and the post-install check could not read a version. */
export const versionUnverified = defineFixture({
  width: 800,
  render: () => (
    <Updates
      updates={{
        entries: [
          {
            provider: { name: 'Codex', mark: 'codex' },
            state: 'outdated',
            currentVersion: null,
            latestVersion: '0.170.0',
            output: 'The installer finished, but the installed version could not be verified.',
            fallbackCommand: 'brew upgrade --cask codex'
          }
        ]
      }}
    />
  )
})

/** Still outdated and ByteBite Code knows no command; Settings is the way on. */
export const stillOutdatedNoCommand = defineFixture({
  width: 800,
  render: () => <Updates updates={updateOutdatedNoCommand} />
})

/** Each state as the bar shows it at rest, the popover closed. */
export const updateIconsAtRest = defineFixture({
  width: 800,
  render: () => (
    <div className="flex w-80 flex-col gap-2">
      {[
        updatesIdle,
        updatesAvailable,
        updateRunning,
        updateFinished,
        updateFailedRun,
        updateStillOutdated,
        updateFailedWithAvailable
      ].map((updates, index) => (
        <div key={index} className="rounded-md bg-sidebar text-sidebar-foreground">
          <StatusBar
            onOpenSettings={() => undefined}
            leading={
              <ProviderUpdateIndicator
                updates={updates}
                onRefresh={() => undefined}
                onUpdate={() => undefined}
                onRetry={() => undefined}
                onDismiss={() => undefined}
              />
            }
          />
        </div>
      ))}
    </div>
  )
})

/** An API-key account has no plan limits; the provider says so instead of a meter. */
export const usageWithoutPlan = defineFixture({
  width: 800,
  render: () => (
    <Frame tall>
      <StatusBarDemo usage={apiKeyUsage} usageOpen />
    </Frame>
  )
})

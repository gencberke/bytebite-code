// Pending owner review (GEN-41): the Notifications page's states the approved page does not show.
// The approved page is `settings/settings:notifications`. Each state below that the app uses is
// marked "wired"; the others are alternatives of the same state for the owner to choose from.
import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { TonedNotice } from '@/components/session-timeline/notice-row'
import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { Spinner } from '@/components/ui/spinner'
import { Switch } from '@/components/ui/switch'
import { NotificationSettings } from './notification-settings'
import { notificationsOff, notificationsOn } from './notification-settings-samples'
import type { NotificationSettingsView } from './notification-settings-view'
import { notificationLabels as labels } from './notification-settings-wording'
import { SettingsPage } from './settings-page'
import { SettingsGroup, SettingsNote, SettingsRow } from './settings-rows'

/** The Notifications page in the Settings window, as the approved `settings:notifications` frames it. */
function Page({ children }: { children: ReactNode }) {
  return (
    <div className="h-150 overflow-hidden rounded-md border">
      <SettingsPage
        pageId="notifications"
        pages={['general', 'appearance', 'session-view', 'notifications', 'providers', 'usage']}
        onPageChange={() => {}}
        onClose={() => {}}
      >
        {children}
      </SettingsPage>
    </div>
  )
}

const page = (view: NotificationSettingsView) => () => (
  <Page>
    <NotificationSettings view={view} onValueChange={() => {}} />
  </Page>
)

/** The approved category rows, for alternatives that change only the master row or the group. */
function Categories({ disabled }: { disabled: boolean }) {
  return (
    <>
      <SettingsRow label={labels.workCompletes} description={labels.workCompletesDescription} disabled={disabled}>
        <Switch aria-label={labels.workCompletes} checked disabled={disabled} />
      </SettingsRow>
      <SettingsRow label={labels.inputNeeded} description={labels.inputNeededDescription} disabled={disabled}>
        <Switch aria-label={labels.inputNeeded} checked disabled={disabled} />
      </SettingsRow>
    </>
  )
}

/** Wired. macOS denied notifications: the reason replaces the master row's place for a description. */
export const permissionDenied = defineFixture({
  width: 1100,
  render: page({ value: notificationsOff, block: 'denied' })
})

/** Wired. Saved on, then withdrawn in System Settings: nothing is delivered and the page says why. */
export const permissionWithdrawn = defineFixture({
  width: 1100,
  render: page({ value: notificationsOn, block: 'denied' })
})

/** Alternative: the reason as a note under the group's rows; the master row stays as approved. */
export const permissionDeniedNote = defineFixture({
  width: 1100,
  render: () => (
    <Page>
      <SettingsGroup title={labels.group} description={labels.groupDescription}>
        <SettingsRow label={labels.master}>
          <Switch aria-label={labels.master} checked={false} />
        </SettingsRow>
        <Categories disabled />
        <SettingsNote>{labels.denied}</SettingsNote>
      </SettingsGroup>
    </Page>
  )
})

/** Alternative: a warning above the group, as the conversation's notices read. */
export const permissionDeniedNotice = defineFixture({
  width: 1100,
  render: () => (
    <Page>
      <TonedNotice
        notice={{
          tone: 'warning',
          title: 'Notifications are off for ByteBite Code in macOS',
          body: 'Allow them in System Settings › Notifications › ByteBite Code, then turn Notifications on here.'
        }}
      />
      <NotificationSettings view={{ value: notificationsOff }} onValueChange={() => {}} />
    </Page>
  )
})

/** Wired. A build that cannot notify offers no switch, only the reason. */
export const unavailable = defineFixture({
  width: 1100,
  render: page({ value: notificationsOff, block: 'unavailable' })
})

/** Alternative: the approved rows, all disabled, with the reason under the master. */
export const unavailableDisabled = defineFixture({
  width: 1100,
  render: () => (
    <Page>
      <SettingsGroup title={labels.group} description={labels.groupDescription}>
        <SettingsRow
          label={labels.master}
          description={
            <span className="flex gap-1.5">
              <ExclamationMarkCircleIcon aria-hidden="true" className="mt-px size-3.5 shrink-0" />
              <span>{labels.unavailable}</span>
            </span>
          }
        >
          <Switch aria-label={labels.master} checked={false} disabled />
        </SettingsRow>
        <Categories disabled />
      </SettingsGroup>
    </Page>
  )
})

/** Alternative: the group's description says it, and its rows are dimmed as a whole. */
export const unavailableGroupDescription = defineFixture({
  width: 1100,
  render: () => (
    <Page>
      <SettingsGroup
        title={labels.group}
        description="Unavailable in this build. The installed app shows notifications."
      >
        <SettingsRow label={labels.master} disabled>
          <Switch aria-label={labels.master} checked={false} disabled />
        </SettingsRow>
        <Categories disabled />
      </SettingsGroup>
    </Page>
  )
})

/** Wired. Turning on waits for macOS: the switch is busy beside a spinner and says what it waits for. */
export const askingPermission = defineFixture({
  width: 1100,
  render: page({ value: notificationsOff, asking: true })
})

/** Alternative: the switch already shows on while macOS answers, without a spinner. */
export const askingPermissionSwitchOn = defineFixture({
  width: 1100,
  render: () => (
    <Page>
      <SettingsGroup title={labels.group} description={labels.groupDescription}>
        <SettingsRow label={labels.master} description={labels.asking}>
          <Switch aria-label={labels.master} checked disabled aria-busy />
        </SettingsRow>
        <Categories disabled />
      </SettingsGroup>
    </Page>
  )
})

/** Alternative: a spinner takes the switch's place until macOS answers. */
export const askingPermissionSpinner = defineFixture({
  width: 1100,
  render: () => (
    <Page>
      <SettingsGroup title={labels.group} description={labels.groupDescription}>
        <SettingsRow label={labels.master} description={labels.asking}>
          <Spinner aria-label={labels.asking} className="size-3.5 text-muted-foreground" />
        </SettingsRow>
        <Categories disabled />
      </SettingsGroup>
    </Page>
  )
})

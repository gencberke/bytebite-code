import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from './settings-page'
import { ProviderManagement, ProviderInstanceEditor } from './provider-management'
import { providerEntries } from './provider-management-samples'
import type { ProviderEntryView } from './provider-management-view'
const actions = { onSave: async () => undefined, onRemove: async () => undefined, onCheck() {}, onAcknowledge() {} }
function page(instances: ProviderEntryView[]) {
  return (
    <div className="h-150">
      <SettingsPage pageId="providers" pages={['providers']} onPageChange={() => {}} onClose={() => {}}>
        <ProviderManagement instances={instances} {...actions} />
      </SettingsPage>
    </div>
  )
}
export const ready = defineFixture({ width: 1100, render: () => page(providerEntries) })
export const checking = defineFixture({
  width: 1100,
  render: () => page(providerEntries.map((instance) => ({ ...instance, status: 'checking' })))
})
export const stale = defineFixture({
  width: 1100,
  render: () =>
    page(
      providerEntries.map((instance) => ({
        ...instance,
        status: 'failed',
        catalogStale: true,
        reason: 'Provider check failed. Retry the check before starting work.'
      }))
    )
})
export const untested = defineFixture({
  width: 1100,
  render: () =>
    page([
      {
        ...providerEntries[0]!,
        status: 'untested',
        version: '0.999.0',
        reason: 'This provider version has not been tested.'
      },
      providerEntries[1]!
    ])
})
export const signedOut = defineFixture({
  width: 1100,
  render: () =>
    page([
      {
        ...providerEntries[0]!,
        status: 'signed-out',
        version: undefined,
        catalog: [],
        reason: 'Provider is signed out. Sign in with the provider, then retry the check.'
      },
      providerEntries[1]!
    ])
})
export const editBound = defineFixture({
  width: 1100,
  render: () => (
    <ProviderInstanceEditor
      value={providerEntries[0]!}
      editing
      identityLocked
      onSave={actions.onSave}
      onClose={() => {}}
    />
  )
})

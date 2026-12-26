import { SettingsPage } from '@/components/settings/settings-page'
import { defineFixture } from '@/fixtures/define-fixture'
import { ConnectionRequestDialog } from './connection-request'
import { DevicesDialog } from './devices-dialog'
import { RemoteSettings } from './remote-settings'
import { sampleRemote, sampleRequest, waitingFor } from './remote-samples'
import type { RemoteView } from './remote-view'

const page = (view: Partial<RemoteView>) => (
  <div className="h-180">
    <SettingsPage pageId="remote" onPageChange={() => {}} onClose={() => {}}>
      <RemoteSettings view={{ ...sampleRemote, ...view }} />
    </SettingsPage>
  </div>
)
const computer = { ...sampleRemote.computer, status: 'Connections off', online: false, allowed: false }

export const signIn = defineFixture({
  width: 1100,
  render: () => page({ stage: 'signIn', username: undefined, computer, devices: [] })
})
export const nameComputer = defineFixture({
  width: 1100,
  render: () => page({ stage: 'name', computer, devices: [] })
})
export const addDevice = defineFixture({ width: 1100, render: () => page({ stage: 'add', devices: [] }) })
export const recoveryCode = defineFixture({
  width: 1100,
  render: () => page({ stage: 'name', recovery: 'K7QF-2M9D-XW4H-8RTC-5VNB' })
})
export const devices = defineFixture({ width: 1100, render: () => page({}) })
export const noDevices = defineFixture({
  width: 1100,
  render: () => page({ devices: [], computer: { ...sampleRemote.computer, status: 'Online' } })
})
export const waitingForApproval = defineFixture({
  width: 1100,
  render: () => page({ devices: waitingFor('windows') })
})
export const connectionsOff = defineFixture({
  width: 1100,
  render: () => page({ computer, startup: undefined })
})
export const problems = defineFixture({
  width: 1100,
  render: () =>
    page({
      error: 'Cannot reach the ByteBite gateway.',
      computer: { ...sampleRemote.computer, online: false, status: 'Status unknown' },
      devices: sampleRemote.devices.map((device) => ({
        ...device,
        online: false,
        open: undefined,
        connect: undefined,
        status: 'Offline · Last seen just now'
      })),
      activity: [
        { id: 'shell', device: 'iPhone', label: 'bytebite-code', kind: 'terminal', attached: true, stop: () => {} }
      ]
    })
})
export const devicesDialog = defineFixture({
  width: 1100,
  render: () => (
    <div className="h-180">
      <DevicesDialog view={sampleRemote} onClose={() => {}} />
    </div>
  )
})
export const connectionRequest = defineFixture({
  width: 1100,
  render: () => (
    <div className="h-180">
      <ConnectionRequestDialog request={sampleRequest()} busy={false} onLater={() => {}} />
    </div>
  )
})
export const requestSetAside = defineFixture({
  width: 1100,
  render: () => page({ requests: [{ ...sampleRequest(), postponed: true }] })
})
export const deviceArrived = defineFixture({
  width: 800,
  render: () => page({ stage: 'add', computer, devices: sampleRemote.devices.slice(2) })
})
export const refusedSignIn = defineFixture({
  width: 800,
  render: () =>
    page({
      stage: 'signIn',
      username: undefined,
      devices: [],
      enrollment: { ...sampleRemote.enrollment, error: 'Check your sign-in details.', google: 'available' }
    })
})

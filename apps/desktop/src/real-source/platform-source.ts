import { RemoteClient } from '@/app/remote-client'
import { RemoteAccess } from '@/app/remote-access'
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { isLinuxPlatform, isWindowsPlatform } from '@/lib/desktop-platform'
import { open } from '@tauri-apps/plugin-dialog'
import type { PlatformSource } from '@/app-source/platform-source'

export const remoteClient = new RemoteClient(
  (action) => invoke('remote_client', { action }),
  (url) => invoke('open_external_link', { url })
)

export const realPlatform: PlatformSource = {
  remote: {
    incoming: new RemoteAccess({ host: (action) => invoke('remote_host', { action }) }),
    client: remoteClient,
    startup: {
      read: () => invoke('read_launch_at_login'),
      change: (on) => invoke('set_launch_at_login', { on })
    }
  },
  requestWindowClose: isLinuxPlatform ? () => getCurrentWindow().close() : undefined,
  chooseWorkspace: () => open({ directory: true, multiple: false })
}

// WebView2 rewrites bare LF to CRLF. WebKitGTK may lack the async clipboard API.
export const writeClipboardText = (text: string) =>
  isWindowsPlatform || isLinuxPlatform ? invoke<void>('copy_text', { text }) : navigator.clipboard.writeText(text)

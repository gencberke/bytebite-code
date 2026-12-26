import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { isLinuxPlatform, isWindowsPlatform } from '@/lib/desktop-platform'
import { open } from '@tauri-apps/plugin-dialog'
import type { PlatformSource } from '@/app-source/platform-source'

export const realPlatform: PlatformSource = {
  requestWindowClose: isLinuxPlatform ? () => getCurrentWindow().close() : undefined,
  chooseWorkspace: () => open({ directory: true, multiple: false })
}

// WebView2 rewrites bare LF to CRLF. WebKitGTK may lack the async clipboard API.
export const writeClipboardText = (text: string) =>
  isWindowsPlatform || isLinuxPlatform ? invoke<void>('copy_text', { text }) : navigator.clipboard.writeText(text)

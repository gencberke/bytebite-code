import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import type { PlatformSource } from '@/app-source/platform-source'

export const realPlatform: PlatformSource = {
  chooseWorkspace: () => open({ directory: true, multiple: false }),
  quit: () => invoke<void>('quit_app')
}

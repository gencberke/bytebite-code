import { open } from '@tauri-apps/plugin-dialog'
import type { PlatformSource } from '@/app-source/platform-source'

export const realPlatform: PlatformSource = {
  chooseWorkspace: () => open({ directory: true, multiple: false })
}

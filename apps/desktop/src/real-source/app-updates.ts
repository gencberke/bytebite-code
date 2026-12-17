import { invoke } from '@tauri-apps/api/core'
import metadata from '../../package.json' with { type: 'json' }
import type { AppUpdateSource } from '../app-source/app-updates'

const key = 'bytebite.appUpdateChannel'

export function appUpdates(): AppUpdateSource {
  let setting
  try {
    setting = localStorage.getItem(key)
  } catch {
    // A disabled webview store must not prevent startup.
  }
  const channel = import.meta.env?.VITE_RELEASE_CHANNEL
  return {
    version: metadata.version,
    channel: setting === 'stable' || setting === 'beta' ? setting : channel === 'beta' ? 'beta' : 'stable',
    automatic: channel === 'stable' || channel === 'beta',
    save: (value) => localStorage.setItem(key, value),
    check: (value) => invoke('check_app_update', { beta: value === 'beta' }),
    install: (value, version) => invoke('install_app_update', { beta: value === 'beta', version })
  }
}

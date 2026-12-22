import { invoke } from '@tauri-apps/api/core'
import metadata from '../../package.json' with { type: 'json' }
import type { AppUpdateSource } from '../app-source/app-updates'

import { installedHistory, recordUpgrade } from '../lib/release-notes'

const key = 'bytebite.appUpdateChannel'

export function updateNotes(body: string) {
  let fence: string | undefined
  for (const line of body.matchAll(/[^\r\n]+/g)) {
    const text = line[0]
    const marker = /^ {0,3}(`{3,}|~{3,})/.exec(text)?.[1]
    if (fence) {
      if (marker?.startsWith(fence) && text.trim() === marker) fence = undefined
    } else if (marker) {
      fence = marker
    } else if (/^ {0,3}#{2,3}[ \t]+Install or update(?:[ \t]+#+)?[ \t]*$/i.test(text)) {
      return body.slice(0, line.index).trim()
    }
  }
  return body.trim()
}

export function appUpdates(): AppUpdateSource {
  let setting: string | null = null
  try {
    setting = localStorage.getItem(key)
  } catch {
    // A disabled webview store must not prevent startup.
  }
  const channel = import.meta.env?.VITE_RELEASE_CHANNEL
  return {
    version: metadata.version,
    history: installedHistory(
      // The Node session harness has no Vite module graph.
      import.meta.env
        ? import.meta.glob<string>('../../releases/*.md', { query: '?raw', import: 'default', eager: true })
        : {},
      metadata.version
    ),
    recordUpgrade() {
      try {
        // Builds before What's New saved the channel before every in-app restart.
        return recordUpgrade(localStorage, metadata.version, setting === 'stable' || setting === 'beta')
      } catch {
        return false
      }
    },
    channel: setting === 'stable' || setting === 'beta' ? setting : channel === 'beta' ? 'beta' : 'stable',
    automatic: channel === 'stable' || channel === 'beta',
    save: (value) => localStorage.setItem(key, value),
    async check(value) {
      const offer = await invoke<[string, string] | null>('check_app_update', { beta: value === 'beta' })
      if (!offer) return null
      const [version, body] = offer
      // The public page also carries platform-specific installation instructions.
      return { version, notes: updateNotes(body) }
    },
    install: (value, version) => invoke('install_app_update', { beta: value === 'beta', version })
  }
}

import { isLinuxPlatform, isWindowsPlatform, usesAppFrame } from '@/lib/desktop-platform'
import { ClipboardWriter } from '@/components/session-timeline/copy-button'
import { WindowControls, WindowControlsArea, type WindowControlsView } from '@/components/app-shell/window-controls'
import { WindowControlsPortal } from '@/components/app-shell/window-controls-portal'
import { windowControlsSource } from '@/real-source/window-controls-source'
import { StrictMode, useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke } from '@tauri-apps/api/core'
import './fonts'
import '@/styles/app.css'
import { TooltipProvider } from '@/components/ui/tooltip'

import { EnvironmentWorkspace } from '@/screens/environment-workspace'
import { desktopAttachmentDrops } from '@/real-source/attachment-drops'
import { saveRemoteDownload } from '@/real-source/remote-download'
import { FirstRunGate } from '@/screens/onboarding-screen'
import { SessionController } from './session-controller'
import { createRealSessionSource } from '@/real-source/session-source'
import { realPlatform, remoteClient, writeClipboardText } from '@/real-source/platform-source'
import { RealWindowClose } from '@/real-source/window-close-source'
import { WindowCloseConfirmation } from '@/screens/window-close-confirmation'
import { createSystemClock } from '@/lib/clock'
import { PresentationClock } from '@/lib/presentation-clock'
import { followAppearance } from './appearance-root'
import { prepareInitialScene } from './use-custom-scenes'
import { openWebLinksInBrowser } from '@/real-source/external-links'

const source = createRealSessionSource()
const stopAppearance = followAppearance(source.appearance)
const stopWebLinks = openWebLinksInBrowser(document, (url) => invoke('open_external_link', { url }))
const controller = new SessionController(source, realPlatform)
const windowClose = new RealWindowClose()
if (import.meta.env.VITE_BYTEBITE_CODE_ACCEPTANCE === '1')
  Object.defineProperty(window, '__BYTEBITE_CODE_HISTORY_METRICS__', { value: controller.historyDiagnostics })
const clock = createSystemClock()
import.meta.hot?.dispose(() => {
  stopAppearance()
  stopWebLinks()
  controller.close()
  windowClose.close()
})

function AppFrame() {
  const [source] = useState(windowControlsSource)
  const [view, setView] = useState<WindowControlsView>({ maximized: false, active: true })
  useEffect(() => source.follow(setView), [source])
  return (
    <WindowControlsPortal>
      <WindowControls
        view={view}
        onMinimize={source.minimize}
        onToggleMaximize={source.toggleMaximize}
        onClose={source.close}
      />
    </WindowControlsPortal>
  )
}

const container = document.getElementById('root')!
if (isWindowsPlatform) document.documentElement.dataset.windowsFrame = ''
if (usesAppFrame) document.documentElement.dataset.backdrop = 'sharp'
// Tauri listens on document for presses on drag regions. Leave native scrollbars
// on scrollable drag headers (tab strips, Dashboard header) to the WebView.
container.addEventListener('mousedown', (event) => {
  const target = event.target
  if (
    target instanceof HTMLElement &&
    target.hasAttribute('data-tauri-drag-region') &&
    ((target.scrollWidth > target.clientWidth && event.offsetY >= target.clientHeight) ||
      (target.scrollHeight > target.clientHeight && event.offsetX >= target.clientWidth))
  ) {
    event.stopPropagation()
  }
})

const root = createRoot(container)
function render(ready: boolean) {
  const app = ready && (
    <ClipboardWriter.Provider value={writeClipboardText}>
      <FirstRunGate controller={controller}>
        <EnvironmentWorkspace
          controller={controller}
          client={remoteClient}
          saveDownload={saveRemoteDownload}
          drops={desktopAttachmentDrops}
        />
      </FirstRunGate>
    </ClipboardWriter.Provider>
  )
  root.render(
    <StrictMode>
      <TooltipProvider>
        <PresentationClock.Provider value={clock}>
          {usesAppFrame ? <WindowControlsArea covered>{app}</WindowControlsArea> : app}
          <WindowCloseConfirmation source={windowClose} />
          {usesAppFrame && <AppFrame />}
        </PresentationClock.Provider>
      </TooltipProvider>
    </StrictMode>
  )
}

if (usesAppFrame) render(false)
// The one startup read of the settings store: the first paint already uses the saved theme and scene, and
// side panels and the settings form start from the same read. The host applies the window's side.
const appearanceReady = source.settingsStore
  .load()
  .then(() => prepareInitialScene(source.customScenes, source.appearance.read().draft.newSessionScene))
// Some Linux desktops blur what is behind the window, so its levels can let more through (main.css).
const backdropReady =
  isLinuxPlatform &&
  invoke<boolean>('window_blurs_backdrop').then(
    (blurred) => {
      if (blurred) document.documentElement.dataset.backdrop = 'blurred'
    },
    () => {}
  )
void Promise.all([appearanceReady, backdropReady, source.pagePreviewReady]).then(() => render(true))

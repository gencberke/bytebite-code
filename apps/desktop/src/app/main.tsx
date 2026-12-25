import { isWindowsPlatform } from '@/lib/desktop-platform'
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

import { SessionScreen } from '@/screens/session-screen'
import { FirstRunGate } from '@/screens/onboarding-screen'
import { SessionController } from './session-controller'
import { createRealSessionSource } from '@/real-source/session-source'
import { realPlatform } from '@/real-source/platform-source'
import { RealWindowClose } from '@/real-source/window-close-source'
import { WindowCloseConfirmation } from '@/screens/window-close-confirmation'
import { createSystemClock } from '@/lib/clock'
import { PresentationClock } from '@/lib/presentation-clock'
import { followAppearance } from './appearance-root'
import { openWebLinksInBrowser } from '@/real-source/external-links'

// WebView2 rewrites bare LF to CRLF, losing the distinction in mixed-line-ending output.
const writeText = (text: string) =>
  isWindowsPlatform ? invoke<void>('copy_text', { text }) : navigator.clipboard.writeText(text)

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

function WindowsFrame() {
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
if (isWindowsPlatform) {
  container.dataset.windowsFrame = ''
  // Tauri listens on document for presses on the session strip. Leave its
  // scrollbar to WebView2 while keeping empty space above it draggable.
  container.addEventListener('mousedown', (event) => {
    const strip = event.target
    if (
      strip instanceof HTMLElement &&
      strip.matches('[data-tab-strip] > nav') &&
      event.offsetY >= strip.clientHeight
    ) {
      event.stopPropagation()
    }
  })
}

const root = createRoot(container)
function render(ready: boolean) {
  const app = ready && (
    <FirstRunGate controller={controller}>
      <ClipboardWriter.Provider value={writeText}>
        <SessionScreen controller={controller} />
      </ClipboardWriter.Provider>
    </FirstRunGate>
  )
  root.render(
    <StrictMode>
      <TooltipProvider>
        <PresentationClock.Provider value={clock}>
          {isWindowsPlatform ? <WindowControlsArea covered>{app}</WindowControlsArea> : app}
          <WindowCloseConfirmation source={windowClose} />
          {isWindowsPlatform && <WindowsFrame />}
        </PresentationClock.Provider>
      </TooltipProvider>
    </StrictMode>
  )
}

if (isWindowsPlatform) render(false)
// The one startup read of the settings store: the first paint already uses the saved theme, and
// side panels and the settings form start from the same read. The host applies the window's side.
void Promise.all([source.settingsStore.load(), source.pagePreviewReady]).then(() => render(true))

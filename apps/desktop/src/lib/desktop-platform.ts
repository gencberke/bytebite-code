// WebView2 identifies both 32-bit and 64-bit Windows as Win32.
export const isWindowsPlatform = typeof navigator !== 'undefined' && /^Win/i.test(navigator.platform)
// WebKitGTK reports Linux followed by the architecture. Only inspect the window,
// since Node also exposes the platform of the machine running the tools.
export const isLinuxPlatform = typeof window !== 'undefined' && /^Linux/i.test(window.navigator?.platform)
export const usesAppFrame = isWindowsPlatform || isLinuxPlatform
export const supportsWindowTransparency = !isLinuxPlatform

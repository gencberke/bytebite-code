// WebView2 identifies both 32-bit and 64-bit Windows as Win32.
export const isWindowsPlatform = typeof navigator !== 'undefined' && /^Win/i.test(navigator.platform)

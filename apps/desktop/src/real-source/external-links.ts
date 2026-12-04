/**
 * Web links that ask for a new window open in the system browser (GEN-245): the webview opens no
 * windows of its own, so without this a sign-in page or a link in a reply does nothing.
 */
export function openWebLinksInBrowser(root: Document, open: (url: string) => Promise<unknown>) {
  const click = (event: MouseEvent) => {
    if (event.defaultPrevented || event.button !== 0) return
    const target = event.target
    const anchor = target instanceof Element ? target.closest<HTMLAnchorElement>('a[href][target="_blank"]') : null
    if (!anchor || !/^https?:$/.test(anchor.protocol)) return
    event.preventDefault()
    void open(anchor.href).catch(() => undefined)
  }
  root.addEventListener('click', click)
  return () => root.removeEventListener('click', click)
}

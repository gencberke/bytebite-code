// There is deliberately no fetch handler. Remote needs a fresh membership
// check even when launched from the Home Screen. Never cache session data.
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()))

function route(data) {
  const hex = /^[0-9a-f]{64}$/
  if (
    !data ||
    typeof data !== 'object' ||
    ![data.hostId, data.clientId, data.eventId].every((id) => typeof id === 'string' && hex.test(id)) ||
    typeof data.reference !== 'string' ||
    !/^[0-9a-f]{32}$/.test(data.reference)
  )
    return null
  const { hostId, clientId, reference, eventId } = data
  return { hostId, clientId, reference, eventId }
}

self.addEventListener('push', (event) => {
  let data
  try {
    data = route(event.data?.json())
  } catch {
    return
  }
  if (!data) return
  event.waitUntil(
    self.registration.showNotification('ByteBite Code', {
      body: 'There is an update on your computer.',
      icon: '/icon.png',
      tag: data.eventId,
      renotify: false,
      data
    })
  )
})

async function activeWindow() {
  const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true })
  const app = windows.filter((client) => {
    const url = new URL(client.url)
    return url.origin === self.location.origin && url.pathname === '/' && !url.search
  })
  if (app.length < 2 || typeof MessageChannel === 'undefined') return app[0]

  // LockInfo.clientId does not reliably match WindowClient.id. Only the tab
  // running Remote answers. Never send notification details with the probe.
  return new Promise((resolve) => {
    const ports = []
    let fallback
    function finish(client) {
      clearTimeout(timer)
      for (const port of ports) port.close()
      resolve(client)
    }
    // An older page may not understand the probe. Keep the most recently
    // focused reachable tab as a fallback instead of opening a duplicate.
    const timer = setTimeout(() => finish(fallback), 600)
    for (const client of app) {
      const { port1, port2 } = new MessageChannel()
      ports.push(port1)
      port1.onmessage = (event) => {
        if (event.data === true) finish(client)
      }
      try {
        client.postMessage({ kind: 'remote-active' }, [port2])
        fallback ??= client
      } catch {
        // The tab may have closed since matchAll.
        port2.close()
      }
    }
    if (!fallback) finish()
  })
}

self.addEventListener('notificationclick', (event) => {
  event.notification.close()
  const data = route(event.notification.data)
  if (!data) return
  event.waitUntil(
    (async () => {
      const client = await activeWindow()
      if (client) {
        client.postMessage({ kind: 'notification', data })
        try {
          await client.focus()
        } catch {
          // Delivery still works when the browser declines to raise the tab.
        }
      } else {
        const hash = new URLSearchParams(data)
        await self.clients.openWindow('/#' + hash)
      }
    })()
  )
})

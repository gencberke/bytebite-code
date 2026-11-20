import { spawnSync } from 'node:child_process'
import { createServer } from 'node:net'

/** Embedded WebDriver ports: 4445 for every app, 4446 for a second host (H4, T5). */
export const WEBDRIVER_PORTS = [4445, 4446]

const listeners = (port) => {
  const lsof = spawnSync('lsof', ['-nP', `-iTCP:${port}`, '-sTCP:LISTEN', '-Fpc'], { encoding: 'utf8' })
  const found = []
  for (const line of (lsof.stdout ?? '').split('\n')) {
    if (line.startsWith('p')) found.push({ pid: Number(line.slice(1)) })
    else if (line.startsWith('c') && found.length) found.at(-1).command = line.slice(1)
  }
  return found
}

const bindable = (port) =>
  new Promise((resolve) => {
    const server = createServer()
    server.once('error', () => resolve(false))
    server.listen(port, '127.0.0.1', () => server.close(() => resolve(true)))
  })

/**
 * A leftover process on a WebDriver port makes every later case fail to start
 * its app. Find holders before the first case and describe each by PID and
 * command; an empty list means the ports are free.
 */
export async function busyWebdriverPorts(ports = WEBDRIVER_PORTS) {
  const busy = []
  for (const port of ports) {
    const holders = listeners(port)
    if (holders.length || !(await bindable(port))) busy.push({ port, holders })
  }
  return busy
}

export function describeBusyPorts(busy) {
  const ports = busy.map(({ port, holders }) => {
    const who = holders.length
      ? holders.map(({ pid, command }) => `PID ${pid} (${command ?? 'unknown command'})`).join(', ')
      : 'a process lsof cannot see'
    return `port ${port} is held by ${who}`
  })
  return `WebDriver ${ports.join('; ')}. Quit it before running native cases.`
}

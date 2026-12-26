import { execFile } from 'node:child_process'
import { promisify } from 'node:util'

const run = promisify(execFile)
async function x11(tool, ...args) {
  const { stdout } = await run(tool, args, { timeout: 5000 })
  return stdout
}

/** On the isolated X11 display, address only the managed client belonging to this launch. */
export async function linuxWindow(pid, mode) {
  if (!Number.isSafeInteger(pid) || pid <= 1) throw new Error('Invalid acceptance host PID')
  const report = { pid, mode, screenLocked: false }
  try {
    process.kill(pid, 0)
  } catch (error) {
    if (error.code === 'ESRCH') return { ...report, running: false }
    throw error
  }
  const clients = (await x11('wmctrl', '-lp'))
    .split('\n')
    .map((row) => row.trim().split(/\s+/, 3))
    .filter(([, , owner]) => Number(owner) === pid)
  if (clients.length !== 1) throw new Error(`Expected one managed X11 window for host ${pid}, got ${clients.length}`)
  const id = clients[0][0]
  const active = await x11('xprop', '-root', '_NET_ACTIVE_WINDOW')
  const props = await x11('xprop', '-id', id, '_NET_WM_PID', '_NET_WM_STATE')
  if (Number(props.match(/_NET_WM_PID\(CARDINAL\) = (\d+)/)?.[1]) !== pid)
    throw new Error(`X11 window ${id} changed owner`)
  const minimized = props.includes('_NET_WM_STATE_HIDDEN')
  const state = {
    ...report,
    running: true,
    windows: minimized ? 0 : 1,
    hidden: minimized,
    minimized,
    maximized: props.includes('_NET_WM_STATE_MAXIMIZED_VERT') && props.includes('_NET_WM_STATE_MAXIMIZED_HORZ'),
    active: Number(active.match(/0x[0-9a-f]+/i)?.[0]) === Number(id)
  }
  // Ask the window manager to send WM_DELETE_WINDOW. Destroying the X11
  // window directly would bypass the host's active-work confirmation.
  switch (mode) {
    case 'state':
      return state
    case 'close':
      await x11('wmctrl', '-i', '-c', id)
      break
    case 'hide':
      await x11('xdotool', 'windowminimize', id)
      break
    case 'restore':
      await x11('wmctrl', '-i', '-a', id)
      break
    case 'maximize':
      await x11('wmctrl', '-i', '-r', id, '-b', 'add,maximized_vert,maximized_horz')
      break
    default:
      throw new Error(`No Linux window helper for ${mode}`)
  }
  return { ...state, requested: { [mode === 'hide' ? 'minimize' : mode]: true } }
}

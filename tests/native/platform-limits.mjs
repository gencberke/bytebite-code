/**
 * Native cases whose means the current platform does not have. Such a case does not run: it
 * reports `unverified` with the reason and never passes or fails, and its suite ends with the
 * runner's unverified outcome, as for physical input that was not exercised.
 */
const limits = {
  win32: {
    T5:
      'Windows ends every process of an owned runtime with the host: each runtime is a Job Object ' +
      'that kills its members when the handle the host holds closes. No work survives host loss, so there ' +
      'is nothing for the relaunch to reap, and the case asserts that work survives.',
    'N7-hidden-window':
      'Hiding the host window on Windows leaves its page visible and drawing: the window hide does not ' +
      'set the WebView2 controller to invisible, so the page keeps reporting visible and receiving ' +
      'animation frames. A hidden host cannot stall a frame wait here, so the case cannot hide one.',
    N4:
      'Workspace Changes are not available on Windows yet (docs/platforms.md): the panel says so and ' +
      'shows no changed file, and the case asserts a shared edit in the Changes panel.',
    PJ7:
      'Session worktrees are not available on Windows yet (docs/platforms.md): New session offers no ' +
      'New worktree, and the case starts its Sessions in worktrees.'
  }
}

/** Why `id` cannot run on this platform, or undefined when it can. */
export const platformLimit = (id) => limits[process.platform]?.[id]

/** The result of a case this platform cannot run. */
export const unverifiedResult = (id, reason) => ({ id, status: 'unverified', unverified: reason, assertions: [] })

/** Ends a suite whose cases otherwise passed but some could not run here. */
export function throwIfUnverified(results) {
  const unverified = results.filter((result) => result.status === 'unverified')
  if (!unverified.length) return
  throw Object.assign(new Error(unverified.map((result) => `${result.id}: ${result.unverified}`).join('; ')), {
    code: 'NATIVE_INPUT_UNVERIFIED'
  })
}

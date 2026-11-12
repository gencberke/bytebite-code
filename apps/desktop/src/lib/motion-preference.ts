/**
 * Whether motion should be reduced right now: an explicit data-motion on <html> wins,
 * otherwise the system setting. Mirrors the motion-safe / motion-reduce variants in main.css.
 */
export function motionReduced(): boolean {
  const override = document.documentElement.dataset.motion
  if (override === 'full') return false
  if (override === 'reduced') return true
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

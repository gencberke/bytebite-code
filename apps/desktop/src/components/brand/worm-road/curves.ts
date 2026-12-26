// The curves the scene is made of: soft steps, rounds, and chance that repeats for the same numbers.

export const clamp = (value: number, least = 0, most = 1) => Math.min(most, Math.max(least, value))
export const mix = (from: number, to: number, share: number) => from + (to - from) * share

/** From 0 to 1, starting and ending gently. */
export function ease(share: number) {
  const t = clamp(share)
  return t * t * (3 - 2 * t)
}

/** Rises over `soft` seconds from `from`, stays, and falls before `to`. */
export const during = (time: number, from: number, to: number, soft: number) =>
  ease((time - from) / soft) * ease((to - time) / soft)

/** The value's place in a round of `length`, never negative. */
export const wrap = (value: number, length: number) => ((value % length) + length) % length

/** Chance from 0 to 1 that is always the same for the same numbers. */
export function chance(a: number, b = 0) {
  const value = Math.sin(a * 127.1 + b * 311.7) * 43758.5453
  return value - Math.floor(value)
}

/** Chance that changes smoothly along `x`. */
export function swell(x: number, seed = 0) {
  const start = Math.floor(x)
  return mix(chance(start, seed), chance(start + 1, seed), ease(x - start))
}

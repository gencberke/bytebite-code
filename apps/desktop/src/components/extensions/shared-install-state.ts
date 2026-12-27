// Simulated progress for the proposal. No file, process or account is touched.
import { useEffect, useRef, useState } from 'react'
import type { Profile } from './extension-samples'
import { initialInstalls, type Install, type Product, type Status } from './shared-samples'

export function useSharedInstalls(initial: Record<string, Install> = initialInstalls) {
  const [installs, update] = useState(initial)
  const timers = useRef<number[]>([])
  useEffect(() => () => timers.current.forEach((timer) => window.clearTimeout(timer)), [])
  const later = (run: () => void) => timers.current.push(window.setTimeout(run, 900))
  const edit = (id: string, change: (install: Install) => Install) =>
    update((all) => (all[id] ? { ...all, [id]: change(all[id]) } : all))
  const set = (id: string, marks: Profile[], status: Status) =>
    edit(id, (install) => ({
      ...install,
      access: { ...install.access, ...Object.fromEntries(marks.map((mark) => [mark, status])) }
    }))
  const start = (product: Product, marks: Profile[]) => {
    set(product.id, marks, 'adding')
    later(() => set(product.id, marks, product.signIn ? 'signIn' : 'ready'))
  }
  return {
    installs,
    edit,
    start,
    add(product: Product, marks: Profile[], project = '', addedBy?: Install['addedBy']) {
      update((all) => ({
        ...all,
        [product.id]: { access: {}, exceptions: {}, automatic: true, project: project || undefined, addedBy }
      }))
      start(product, marks)
    },
    signIn(product: Product, mark: Profile) {
      set(product.id, [mark], 'waiting')
      later(() => set(product.id, [mark], 'ready'))
    },
    turnOff: (product: Product, mark: Profile) => set(product.id, [mark], 'off'),
    remove: (product: Product) =>
      update((all) => Object.fromEntries(Object.entries(all).filter(([id]) => id !== product.id)))
  }
}
export type SharedInstalls = ReturnType<typeof useSharedInstalls>

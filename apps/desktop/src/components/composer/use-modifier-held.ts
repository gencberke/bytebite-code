import { useEffect, useState } from 'react'
import { hasModKey } from '@/lib/platform-keys'

/** Whether the platform's command modifier is held, so Send can name its alternate action. */
export function useModifierHeld(enabled: boolean): boolean {
  const [held, setHeld] = useState(false)

  useEffect(() => {
    if (!enabled) return
    const update = (event: KeyboardEvent) => setHeld(hasModKey(event))
    const release = () => setHeld(false)
    window.addEventListener('keydown', update)
    window.addEventListener('keyup', update)
    window.addEventListener('blur', release)
    return () => {
      window.removeEventListener('keydown', update)
      window.removeEventListener('keyup', update)
      window.removeEventListener('blur', release)
      setHeld(false)
    }
  }, [enabled])

  return enabled && held
}

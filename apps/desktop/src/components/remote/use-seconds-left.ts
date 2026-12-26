import { useEffect, useState } from 'react'

export function useSecondsLeft(expires: number) {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => {
      const current = Date.now()
      setNow(current)
      if (current >= expires) clearInterval(timer)
    }, 1000)
    return () => clearInterval(timer)
  }, [expires])
  return Math.max(0, Math.ceil((expires - now) / 1000))
}

export const countdown = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`

import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { CheckLgIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import type { InstalledExtension } from './extension-view'
import { harnessNames } from './server-products'

type Progress = { state: 'waiting' | 'done' | 'failed'; message?: string }

/** Sign-ins the user started on this page. Leaving the page stops the ones still waiting. */
export function useServerSignIns() {
  const [progress, update] = useState<Record<string, Progress | undefined>>({})
  const running = useRef(new Map<string, AbortController>())
  useEffect(() => {
    const waiting = running.current
    return () => waiting.forEach((controller) => controller.abort())
  }, [])
  const set = (id: string, next?: Progress) => update((all) => ({ ...all, [id]: next }))
  return {
    progress,
    cancel: (id: string) => running.current.get(id)?.abort(),
    async start(item: InstalledExtension) {
      if (!item.signIn || running.current.has(item.id)) return
      const controller = new AbortController()
      running.current.set(item.id, controller)
      set(item.id, { state: 'waiting' })
      try {
        await item.signIn(controller.signal)
        set(item.id, { state: 'done' })
      } catch (e) {
        set(
          item.id,
          controller.signal.aborted
            ? undefined
            : { state: 'failed', message: e instanceof Error ? e.message : String(e) }
        )
      } finally {
        running.current.delete(item.id)
      }
    }
  }
}
export type ServerSignIns = ReturnType<typeof useServerSignIns>

export function ServerSignIn({
  item,
  name,
  signIns
}: {
  item: InstalledExtension
  name: string
  signIns: ServerSignIns
}) {
  const harness = harnessNames(item.target)
  if (!item.signIn) return <span className="text-muted-foreground">Sign in from {harness}</span>
  const progress = signIns.progress[item.id]
  if (progress?.state === 'waiting')
    return (
      <span className="inline-flex items-center gap-2 text-muted-foreground">
        <PendingIcon className="size-3.5" />
        Finish in your browser
        <Button
          size="sm"
          variant="ghost"
          aria-label={'Cancel sign-in to ' + name + ' for ' + harness}
          onClick={() => signIns.cancel(item.id)}
        >
          Cancel
        </Button>
      </span>
    )
  if (progress?.state === 'done')
    return (
      <span className="inline-flex items-center gap-1.5 text-muted-foreground">
        <CheckLgIcon className="size-3.5" />
        Signed in
      </span>
    )
  return (
    <Button
      size="sm"
      variant="outline"
      aria-label={'Sign in to ' + name + ' for ' + harness}
      onClick={() => void signIns.start(item)}
    >
      {progress ? 'Try sign-in again' : 'Sign in'}
    </Button>
  )
}

export function SignInError({ item, signIns }: { item: InstalledExtension; signIns: ServerSignIns }) {
  const message = signIns.progress[item.id]?.message
  return message ? (
    <p role="alert" className="basis-full text-destructive">
      {message}
    </p>
  ) : null
}

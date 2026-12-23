import { useEffect, useRef, type ReactNode } from 'react'

type DropListener = (accepts: () => boolean) => () => void

/**
 * Owns native file drops while its composer is mounted. A composer covered by
 * a modal dialog (which hides the rest of the app from assistive technology)
 * or one that `accepts` refuses, such as during a Session switch, takes no drop.
 */
export function ComposerDropOwner({
  listenDrag,
  accepts,
  children
}: {
  listenDrag: DropListener
  accepts: () => boolean
  children: ReactNode
}) {
  const owner = useRef<HTMLDivElement>(null)
  const latest = useRef(accepts)
  useEffect(() => {
    latest.current = accepts
  })
  useEffect(
    () =>
      listenDrag(() => {
        const element = owner.current
        // Native file grants have no pointer coordinates. Only the active pane may claim the gesture.
        return (
          !!element?.isConnected &&
          !element.closest('[aria-hidden="true"], [inert], [data-pane-active="false"]') &&
          latest.current()
        )
      }),
    [listenDrag]
  )
  return (
    <div ref={owner} className="contents">
      {children}
    </div>
  )
}

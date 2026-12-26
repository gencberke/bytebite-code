import { useLayoutEffect, useState, type CSSProperties } from 'react'

// On mobile the keyboard can cover the layout viewport without changing dvh.
// Only these forms follow its visible area, leaving the workspace independent.
export function useFormViewport() {
  const [style, setStyle] = useState<CSSProperties>()
  useLayoutEffect(() => {
    const viewport = window.visualViewport
    if (!viewport) return
    let frame = 0
    const update = () => {
      setStyle({
        '--form-height': viewport.height + 'px',
        '--form-top': viewport.offsetTop + 'px'
      } as CSSProperties)
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        const field = document.activeElement
        if (field instanceof HTMLInputElement && field.closest('.bb-dialog, .bba-auth')) {
          field.scrollIntoView({ block: 'nearest' })
        }
      })
    }
    update()
    viewport.addEventListener('resize', update)
    viewport.addEventListener('scroll', update)
    return () => {
      cancelAnimationFrame(frame)
      viewport.removeEventListener('resize', update)
      viewport.removeEventListener('scroll', update)
    }
  }, [])
  return style
}

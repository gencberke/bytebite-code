import { isMacPlatform } from '@/lib/platform-keys'

/** Room for the macOS traffic lights, which the window draws over the titlebar's left edge. */
export function WindowControlsInset() {
  return isMacPlatform ? <span aria-hidden="true" className="w-20 shrink-0" /> : null
}

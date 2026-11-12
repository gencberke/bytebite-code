import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

// The custom type steps in styles/main.css. Without them, tailwind-merge reads `text-row`
// as a color and drops it when a real color class follows.
const twMerge = extendTailwindMerge({
  extend: { theme: { text: ['2xs', '3xs', 'row', 'chat-code'] } }
})

/** Joins class names and resolves conflicting Tailwind utilities, last one wins. */
export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs))
}

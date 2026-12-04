import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

// The custom steps and recipes in styles/main.css. Without them, tailwind-merge reads
// `text-row` as a color and drops it when a real color class follows, and cannot tell that
// `h-control-sm` and `h-6`, or `focus-ring` and `focus-ring-inset`, replace each other.
const twMerge = extendTailwindMerge<'focus-indicator' | 'text-breathe'>({
  extend: {
    theme: {
      text: ['2xs', 'row', 'reading', 'chat-code', 'label'],
      spacing: ['control-2xs', 'control-xs', 'control-sm', 'control-md', 'control-lg', 'bar', 'bar-sm'],
      shadow: ['floating'],
      ease: ['settle']
    },
    classGroups: {
      transition: [{ transition: ['control'] }],
      'focus-indicator': ['focus-ring', 'focus-ring-inset', 'focus-field'],
      // An animation recipe, not a text color: it keeps the color class beside it.
      'text-breathe': ['text-breathe']
    }
  }
})

/** Joins class names and resolves conflicting Tailwind utilities, last one wins. */
export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs))
}

/** The day the Turns below it began: Today, Yesterday or the date. */
export function DayLine({ label }: { label: string }) {
  return (
    <p data-slot="day-line" className="text-center text-xs text-chat-foreground-faint">
      {label}
    </p>
  )
}

import { DropdownMenuItem } from '@/components/ui/dropdown-menu'

/** The last entry of the titlebar's "More" menu: quits the app and stops its provider work. */
export function QuitMenuItem({ onQuit }: { onQuit: () => void }) {
  return <DropdownMenuItem onSelect={onQuit}>Quit Sphyrna</DropdownMenuItem>
}

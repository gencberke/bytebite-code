import { createLucideIcon } from 'lucide-react'

/*
 * The panel toggles' marks, drawn on Lucide's grid with its default stroke so they sit with the
 * other icons: a soft window with a short rounded bar along one side, the panel floating inside
 * it like the app's own inset panel. Lucide's square PanelLeft/PanelRight read heavier.
 */
const frame = ['rect', { x: '2', y: '4', width: '20', height: '16', rx: '5', key: 'frame' }] as const

/** The left sidebar's toggle. */
export const SidebarLeftIcon = createLucideIcon('sidebar-left', [[...frame], ['path', { d: 'M7 8.5v7', key: 'bar' }]])

/** The right side panel's toggle. */
export const SidebarRightIcon = createLucideIcon('sidebar-right', [
  [...frame],
  ['path', { d: 'M17 8.5v7', key: 'bar' }]
])

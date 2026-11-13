// Engine slices establish formatting on their paths. Existing U1
// composites retain their baseline formatting until touched; no bulk cleanup.
export const formatPaths = [
  '*.json',
  '*.mjs',
  'pnpm-workspace.yaml',
  'scripts/**/*.mjs',
  'tests/**/*.mjs',
  'apps/desktop/package.json',
  'apps/desktop/src-tauri/*.json',
  'apps/desktop/src-tauri/capabilities/*.json',
  'apps/desktop/src/{app,app-source,real-source,mock}/**/*.{ts,tsx}',
  'apps/desktop/src/lib/{clock,presentation-clock}.{ts,tsx}',
  'apps/desktop/src/screens/**/*.{ts,tsx}',
  'apps/desktop/src/fixtures/fixture-gallery.tsx',
  'apps/desktop/src/components/session-list/session-interaction-demo.tsx',
  'apps/desktop/src/components/session-list/session-{row,card}.fixture.tsx',
  'apps/desktop/src/components/session-search/session-search-palette.tsx',
  'apps/desktop/src/components/composer/{composer,send-button}.tsx',
  'apps/desktop/src/components/session-list/{session-row,session-list-view,provider-mark,session-list-groups,session-menu,session-menu.fixture,session-surface,session-title-editor,delete-session-dialog}.{ts,tsx}',
  'apps/desktop/src/components/new-session/{project-picker,new-session-launch,launch-connection,launch-connection.fixture}.tsx',
  'apps/desktop/src/components/composer/{model-options-picker,effort-panel,composer.fixture}.tsx',
  'apps/desktop/src/components/session-requests/request-receipt.tsx',
  'apps/desktop/src/components/status-bar/status-bar.tsx',
  'apps/desktop/src/components/new-session/provider-setup*.{ts,tsx}',
  'apps/desktop/src/components/session-requests/{approval-card,request-view}.{ts,tsx}',
  'apps/desktop/src/components/session-timeline/{timeline-view,turn-bar,session-turn,session-turn.fixture,tool-line,tool-run,tool-run.fixture}.{ts,tsx}'
]

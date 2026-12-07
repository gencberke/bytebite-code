import tseslint from 'typescript-eslint'

// Import boundaries (docs/architecture.md, "UI and engine seam"; docs/design/STYLEGUIDE.md, "Layers").
// The patterns are regular expressions on the import text, so `@/app/x` and `../app/x` both match.
const src = 'apps/desktop/src'
const segment = (name) => `(^|/)${name}(/|$)`
// no-restricted-imports does not see `import('...')`, so the same patterns also guard dynamic imports.
const restrict = (...patterns) => ({
  'no-restricted-imports': ['error', { patterns }],
  'no-restricted-syntax': [
    'error',
    ...patterns.map(({ regex, message }) => ({
      selector: `ImportExpression > Literal[value=/${regex.replaceAll('/', '\\/')}/]`,
      message
    }))
  ]
})

// Icons come from components/ui/icons only (docs/design/STYLEGUIDE.md, "Components"; D-67).
const iconSource = {
  regex: '^lucide-react$',
  message: 'Import icons from components/ui/icons, so one family and one set of defaults hold everywhere.'
}
// Composites and primitives show data they are given. They never reach the platform, the contracts,
// the engine connection or the stores; screens hold that wiring.
const componentBoundaries = [
  { regex: '^@tauri-apps/', message: 'Components do not call Tauri. Screens and real-source own platform calls.' },
  { regex: segment('generated'), message: 'Components do not import contracts. Map them to a view type in a screen.' },
  { regex: segment('app'), message: 'Components do not import stores or controllers. Screens hold the wiring.' },
  { regex: segment('app-source'), message: 'Components do not import source ports. Screens hold the wiring.' },
  { regex: segment('real-source'), message: 'Components do not import the real source.' },
  { regex: segment('screens'), message: 'A lower layer never imports a higher one.' }
]

// Screens map and compose (docs/design/STYLEGUIDE.md, "Layers"): no copy, state or effects of their own.
// A screen's strings are selectors, identifiers and codes; visible copy lives in a component's wording module.
const letter = '/[A-Za-z]/'
// Props that carry copy: native ones, the components' own (label, description, tooltip, disabledReason,
// timeLabel, sessionTitle, previewMessage, ...) and object keys of the same names in view mappings.
const copyName =
  '/^(aria-(label|description|placeholder|roledescription|valuetext)|alt|placeholder|title|label|description|' +
  'tooltip|text|hint|caption|heading|message|notice|reason|summary|details?|error|warning|body|prompt|subject)$|' +
  '[a-z](Label|Title|Text|Description|Tooltip|Hint|Message|Notice|Reason|Caption|Detail|Error|Warning|Placeholder|Summary)$/'
// A literal with a letter given as the value itself or as a branch of `a ? 'x' : 'y'` / `a && 'x'`.
const copyValues = (parent) =>
  ['', ' > :matches(ConditionalExpression, LogicalExpression)'].flatMap((branch) => [
    `${parent}${branch} > Literal[value=${letter}]`,
    `${parent}${branch} > TemplateLiteral:has(> TemplateElement[value.raw=${letter}])`
  ])
const copyMessage = "Copy belongs to the component that renders it: put it in that component's wording module."
const screenCopy = [
  `JSXText[value=${letter}]`,
  ...copyValues(':matches(JSXElement, JSXFragment) > JSXExpressionContainer'),
  ...copyValues(`JSXAttribute[name.name=${copyName}]`),
  ...copyValues(`JSXAttribute[name.name=${copyName}] > JSXExpressionContainer`),
  ...copyValues(`Property[key.name=${copyName}]`)
].map((selector) => ({ selector, message: copyMessage }))
const stateHook = '/^use(State|Reducer|Effect|LayoutEffect)$/'
const screenState = {
  selector: `CallExpression:matches([callee.name=${stateHook}], [callee.property.name=${stateHook}])`,
  message:
    'Screens map and compose; state and effects belong to stores (app/) or components. ' +
    'An allowed screen hook is listed with its reason in eslint.config.mjs.'
}
const screens = `${src}/screens`
// The screens that may still hold state or effects, each with its reason. Any other screen file may not.
const screenStateAllowed = [
  // Ends a native attachment inspection when the attachment target changes or Settings opens or closes.
  `${screens}/attachment-inspection.tsx`,
  // Subscribes to native file drops for as long as its composer is mounted.
  `${screens}/composer-drop-owner.tsx`,
  // Layout effects that keep the last accepted file change and output size and the previous tool groups.
  `${screens}/history-work.tsx`,
  // History paging: resets on a new page, reads rows scrolled into view and follows the latest entry.
  `${screens}/history-collection.tsx`,
  // Loads a native attachment preview and holds its result and retry attempt.
  `${screens}/native-attachment-preview.tsx`,
  // The sidebar's own UI state: collapsed projects, renaming and removing a project.
  `${screens}/session-sidebar.tsx`,
  // Paging and data wiring for a Session's history: pending, failed and edge-check state.
  `${screens}/use-session-paging.ts`,
  // Reads a Session's subagent pages for its list and counts, with the failed read's retry (GEN-308).
  `${screens}/use-session-subagents.ts`,
  // The frame's own UI state (Settings open, renaming, deleting, collapsed) and the Changes query lifetime.
  `${screens}/session-screen.tsx`,
  // An expanded task row holds its output watch; a provider-origin turn loads its task header.
  `${screens}/session-background-tasks.tsx`,
  // A mounted nested history collection holds its cache entry for its lifetime.
  `${screens}/use-history-child.ts`,
  // A mounted reader of a delegated child's own history holds the child's view for its lifetime (GEN-69).
  `${screens}/use-delegated-child-history.ts`,
  // A deferred screen chooses once per mount whether its code has arrived, so arriving never remounts it.
  `${screens}/deferred-screen.tsx`
]
export default tseslint.config(
  { ignores: ['**/node_modules/**', '**/dist/**', '**/target/**', '**/gen/**', '**/generated/**', 'artifacts/**'] },
  ...tseslint.configs.recommended,
  {
    files: [`${src}/**/*.ts`, `${src}/**/*.tsx`],
    rules: { '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_', varsIgnorePattern: '^_' }] }
  },
  {
    // One icon family from one place (docs/design/STYLEGUIDE.md, "Components"; D-67).
    files: [`${src}/**/*.ts`, `${src}/**/*.tsx`],
    rules: restrict(iconSource)
  },
  {
    files: [`${src}/components/**/*.ts`, `${src}/components/**/*.tsx`],
    rules: restrict(iconSource, ...componentBoundaries)
  },
  {
    // The icon module is the one place that may take an icon from Lucide. A later block replaces the
    // rule's options, so it keeps the component boundaries without the icon rule.
    files: [`${src}/components/ui/icons.tsx`],
    rules: restrict(...componentBoundaries)
  },
  {
    // Stores and controllers produce domain state; screens map it to component view types.
    // main.tsx is the composition root that mounts the screen tree, so it may import components.
    files: [`${src}/app/**/*.ts`, `${src}/app/**/*.tsx`],
    ignores: [`${src}/app/main.tsx`],
    rules: restrict({
      regex: segment('components'),
      message: 'Stores and controllers do not import components. Map their state to a view type in a screen.'
    })
  },
  {
    files: [`${screens}/**/*.ts`, `${screens}/**/*.tsx`],
    rules: { 'no-restricted-syntax': ['error', ...screenCopy, screenState] }
  },
  {
    // A later block replaces the rule's options, so the allowed files keep the copy selectors.
    files: screenStateAllowed,
    rules: { 'no-restricted-syntax': ['error', ...screenCopy] }
  },
  {
    files: ['scripts/**/*.mjs', 'tests/**/*.mjs', '*.mjs'],
    languageOptions: { globals: { process: 'readonly', console: 'readonly', document: 'readonly' } }
  }
)

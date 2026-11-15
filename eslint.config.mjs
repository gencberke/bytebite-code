import tseslint from 'typescript-eslint'

// Import boundaries (docs/architecture.md, "UI and engine seam"; docs/design/STYLEGUIDE.md, "Layers").
// The patterns are regular expressions on the import text, so `@/mock/x` and `../mock/x` both match.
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
const mockCode = {
  regex: segment('mock'),
  message: 'The real app must not import mock code. Only the mock entry (app/mock-main.tsx) composes it.'
}
const realSource = {
  regex: segment('real-source'),
  message: 'Mock code must not import the real source (Tauri connection and platform calls).'
}

export default tseslint.config(
  { ignores: ['**/node_modules/**', '**/dist/**', '**/target/**', '**/gen/**', '**/generated/**', 'artifacts/**'] },
  ...tseslint.configs.recommended,
  {
    files: [`${src}/**/*.ts`, `${src}/**/*.tsx`],
    rules: { '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_', varsIgnorePattern: '^_' }] }
  },
  {
    // Composites and primitives show data they are given. They never reach the platform, the contracts,
    // the engine connection or the stores; screens hold that wiring.
    files: [`${src}/components/**/*.ts`, `${src}/components/**/*.tsx`],
    rules: restrict(
      { regex: '^@tauri-apps/', message: 'Components do not call Tauri. Screens and real-source own platform calls.' },
      {
        regex: segment('generated'),
        message: 'Components do not import contracts. Map them to a view type in a screen.'
      },
      { regex: segment('app'), message: 'Components do not import stores or controllers. Screens hold the wiring.' },
      { regex: segment('app-source'), message: 'Components do not import source ports. Screens hold the wiring.' },
      { regex: segment('real-source'), message: 'Components do not import the real source.' },
      { regex: segment('screens'), message: 'A lower layer never imports a higher one.' },
      mockCode
    )
  },
  {
    // Real application code. The mock entry is the one file here that composes mock code.
    files: [
      `${src}/app/**/*.ts`,
      `${src}/app/**/*.tsx`,
      `${src}/app-source/**/*.ts`,
      `${src}/real-source/**/*.ts`,
      `${src}/screens/**/*.ts`,
      `${src}/screens/**/*.tsx`,
      `${src}/lib/**/*.ts`,
      `${src}/lib/**/*.tsx`
    ],
    ignores: [`${src}/app/mock-main.tsx`],
    rules: restrict(mockCode)
  },
  {
    // Mock code and the mock entry never reach the real source.
    files: [`${src}/mock/**/*.ts`, `${src}/mock/**/*.tsx`, `${src}/app/mock-main.tsx`],
    rules: restrict(realSource)
  },
  {
    files: ['scripts/**/*.mjs', 'tests/**/*.mjs', '*.mjs'],
    languageOptions: { globals: { process: 'readonly', console: 'readonly', document: 'readonly' } }
  }
)

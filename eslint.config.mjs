import tseslint from 'typescript-eslint'
export default tseslint.config(
  { ignores: ['**/node_modules/**', '**/dist/**', '**/target/**', '**/gen/**', '**/generated/**', 'artifacts/**'] },
  ...tseslint.configs.recommended,
  {
    files: ['apps/desktop/src/**/*.ts', 'apps/desktop/src/**/*.tsx'],
    rules: { '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_', varsIgnorePattern: '^_' }] }
  },
  {
    files: ['scripts/**/*.mjs', 'tests/**/*.mjs', '*.mjs'],
    languageOptions: { globals: { process: 'readonly', console: 'readonly', document: 'readonly' } }
  }
)

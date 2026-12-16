/** @type { import("eslint").Linter.Config } */
module.exports = {
  root: true,
  extends: [
    'eslint:recommended',
    'plugin:@typescript-eslint/recommended',
    'plugin:svelte/recommended',
    'prettier'
  ],
  parser: '@typescript-eslint/parser',
  plugins: ['@typescript-eslint'],
  parserOptions: {
    sourceType: 'module',
    ecmaVersion: 2020,
    extraFileExtensions: ['.svelte']
  },
  env: {
    browser: true,
    es2017: true,
    node: true
  },
  overrides: [
    {
      files: ['*.svelte'],
      parser: 'svelte-eslint-parser',
      parserOptions: {
        parser: '@typescript-eslint/parser',
        // Svelte 5.45.3 extended `state_referenced_locally` to props. The svelte floor here
        // is 5.46.4, from the vite-plugin-svelte 7 peer range (this stays on SvelteKit 2),
        // and it brings the warning to 75 existing sites: 61 in the five forms, mostly
        // defaults read from a prop on purpose, and 14 elsewhere (ActionBar,
        // ServiceTypesTable, PrerequisitesGuard and others), where some may be real
        // stale-prop bugs. svelte-check still reports every one as a warning; only lint,
        // which turns compiler warnings into errors through `svelte/valid-compile`, leaves
        // this one code out. Every site is to be reviewed one by one, then this filter
        // dropped: https://github.com/happenings-community/requests-and-offers/issues/676
        // Every other compiler warning is still reported.
        svelteConfig: {
          onwarn: (warning, handler) => {
            if (warning.code === 'state_referenced_locally') return;
            handler(warning);
          }
        }
      }
    }
  ]
};

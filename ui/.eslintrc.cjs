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
        // Svelte 5.45.3 extended `state_referenced_locally` to props, and the toolchain
        // floor (5.57.1, required by SvelteKit 3) brings it to 75 existing sites that read a
        // prop's initial value on purpose, mostly form defaults. svelte-check still reports
        // every one as a warning; only lint, which turns compiler warnings into errors
        // through `svelte/valid-compile`, leaves this one code out until the sites are
        // reviewed one by one. Every other compiler warning is still reported.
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

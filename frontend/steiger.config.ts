import fsd from '@feature-sliced/steiger-plugin'
import { defineConfig } from 'steiger'

export default defineConfig([
  { ignores: ['./src/shared/api/generated/**', '**/__fixtures__/**', '**/fixtures/**'] },
  ...fsd.configs.recommended,
  { files: ['./src/shared/assets/**'], rules: { 'fsd/segments-by-purpose': 'off' } },
  { files: ['./src/app/providers/**'], rules: { 'fsd/segments-by-purpose': 'off' } },
  // Named by the spec (section 3) and used by one page each.
  {
    files: ['./src/features/auth-login/**', './src/features/auth-logout/**'],
    rules: { 'fsd/insignificant-slice': 'off' },
  },
  // Used by the calculator page only.
  {
    files: [
      './src/features/calc-run/**',
      './src/features/calc-reset/**',
      './src/widgets/calc-form/**',
      './src/widgets/calc-result/**',
      './src/features/calc-export/**',
      './src/features/matrix-open/**',
      './src/widgets/mobile-bar/**',
    ],
    rules: { 'fsd/insignificant-slice': 'off' },
  },
  // Used by the calculator page only.
  {
    files: ['./src/entities/form-schema/**', './src/entities/calc-result/**'],
    rules: { 'fsd/insignificant-slice': 'off' },
  },
  // Admin users screen: each slice is used by that one page or its single widget.
  {
    files: [
      './src/entities/user/**',
      './src/features/user-create/**',
      './src/features/user-list-filter/**',
      './src/features/user-actions/**',
      './src/widgets/create-user-panel/**',
      './src/widgets/users-table/**',
    ],
    rules: { 'fsd/insignificant-slice': 'off' },
  },
  // Admin downloads screen: each slice is used by that one page or its single widget.
  {
    files: [
      './src/entities/download/**',
      './src/features/download-file/**',
      './src/widgets/downloads-dashboard/**',
    ],
    rules: { 'fsd/insignificant-slice': 'off' },
  },
  // PAT matrix screen: used by that one page.
  {
    files: ['./src/entities/pat-matrix/**', './src/widgets/pat-matrix/**'],
    rules: { 'fsd/insignificant-slice': 'off' },
  },
])

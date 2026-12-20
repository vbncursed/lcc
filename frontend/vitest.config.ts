import { defineConfig, mergeConfig } from 'vitest/config'

import viteConfig from './vite.config.ts'

export default mergeConfig(
  viteConfig,
  defineConfig({
    test: {
      environment: 'jsdom',
      globals: false,
      setupFiles: ['./src/test/setup.ts'],
      include: ['src/**/*.test.{ts,tsx}'],
      coverage: {
        provider: 'v8',
        include: ['src/**/*.{ts,tsx}'],
        exclude: [
          'src/test/**',
          'src/**/*.test.{ts,tsx}',
          'src/shared/api/generated/**',
          'src/app/main.tsx',
        ],
        thresholds: {
          lines: 80,
          'src/shared/ui/**': { lines: 90 },
          'src/shared/lib/**': { lines: 90 },
        },
      },
    },
  }),
)

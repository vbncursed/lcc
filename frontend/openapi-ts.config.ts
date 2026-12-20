import { defineConfig } from '@hey-api/openapi-ts'

export default defineConfig({
  input: '../backend/services/gateway/tests/snapshots/openapi.json',
  output: 'src/shared/api/generated',
  plugins: [
    '@hey-api/typescript',
    '@hey-api/sdk',
    '@hey-api/client-fetch',
    '@tanstack/react-query',
  ],
})

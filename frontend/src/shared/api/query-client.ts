import { QueryClient } from '@tanstack/react-query'

// The catalog is replaced wholesale by an admin import; a long-lived tab picks it up on focus.
export const CATALOG_STALE_MS = 5 * 60 * 1000

export const queryClient = new QueryClient()

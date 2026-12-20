import type { ApiProblem } from '@/shared/api'

// Reset and toggle are idempotent, so a repeat is safe after a lost response or a 503.
// Create is not: callers decide for themselves (a repeat after a lost response meets 409).
export const isRetryable = ({ status }: ApiProblem) => status === 503 || status === 0

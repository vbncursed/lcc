import { z } from 'zod'

// zod probes Function("") to detect eval; under a strict CSP that raises a violation on every load.
z.config({ jitless: true })

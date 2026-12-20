import { useEffect, useState } from 'react'
import { useWatch, type Control } from 'react-hook-form'

import type { FormSchema } from '@/entities/form-schema'
import type { RawValues } from '@/features/calc-run'

import { useSessionStore } from '@/entities/session'
import { buildRequest, validateInput } from '@/features/calc-run'
import { calculate } from '@/shared/api'

const DEBOUNCE_MS = 800

type Hint = { key: string; text: string }

async function fetchHint(
  version: number,
  payload: string,
  signal: AbortSignal,
  owner: string | null,
) {
  try {
    const { data } = await calculate({
      body: { catalog_version: version, params: JSON.parse(payload) },
      signal,
    })
    if (signal.aborted || owner !== useSessionStore.getState().email) {
      return undefined
    }
    return data?.catalog_version === version ? data.fields.p75?.hint : undefined
  } catch {
    return undefined
  }
}

function useBackgroundHint(enabled: boolean, version: number, payload: string, key: string) {
  const [hint, setHint] = useState<Hint | null>(null)
  useEffect(() => {
    if (!enabled) {
      return undefined
    }
    const controller = new AbortController()
    const owner = useSessionStore.getState().email
    const timer = setTimeout(async () => {
      const text = await fetchHint(version, payload, controller.signal, owner)
      if (text && !controller.signal.aborted) {
        setHint({ key, text })
      }
    }, DEBOUNCE_MS)
    return () => {
      clearTimeout(timer)
      controller.abort()
    }
  }, [enabled, version, payload, key])
  return enabled && hint?.key === key ? hint.text : undefined
}

export function useCostHint(
  control: Control<RawValues>,
  schema: FormSchema,
  version: number,
  open: boolean,
) {
  const values = useWatch({ control })
  const valid = Object.keys(validateInput(schema, values)).length === 0
  const payload = JSON.stringify(buildRequest(schema, values))
  const key = `${version}:${payload}`
  const enabled = open && valid && schema.fields.some((field) => field.id === 'p75')
  return useBackgroundHint(enabled, version, payload, key)
}

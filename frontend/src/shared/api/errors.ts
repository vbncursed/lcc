export type ApiProblem = {
  status: number
  code: string
  message: string
  field?: string
  // Seconds from the Retry-After header of a 429 response; absent when missing or not a number.
  retryAfterSecs?: number
}

// One text for "the service did not answer": 0 (no connection) and every 5xx.
export const UNAVAILABLE_MESSAGE = 'Сервис временно недоступен. Повторите позже.'

const MESSAGES: Record<string, string> = {
  invalid_argument: 'Проверьте введённые данные',
  read_only: 'Только чтение: изменения недоступны',
  unauthorized: 'Нужно войти в систему',
  forbidden: 'Недостаточно прав для этого действия',
  not_found: 'Запись не найдена',
  conflict: 'Действие конфликтует с текущим состоянием данных',
  failed_precondition: 'Расчёт невозможен для этих данных',
  payload_too_large: 'Слишком большой объём данных',
  unavailable: UNAVAILABLE_MESSAGE,
  network: UNAVAILABLE_MESSAGE,
}
const rateLimitedMessage = (retryAfterSecs?: number) =>
  retryAfterSecs === undefined
    ? 'Слишком много попыток. Повторите позже.'
    : `Слишком много попыток. Повторите через ${Math.max(1, Math.ceil(retryAfterSecs / 60))} мин.`
function rateLimited(retryAfter?: string | null): ApiProblem {
  // Only whole seconds: an HTTP-date form is treated as missing.
  const secs = /^\d+$/.test(retryAfter ?? '') ? Number(retryAfter) : undefined
  const problem: ApiProblem = {
    status: 429,
    code: 'rate_limited',
    message: rateLimitedMessage(secs),
  }
  if (secs !== undefined) {
    problem.retryAfterSecs = secs
  }
  return problem
}
const FALLBACK = 'Не удалось выполнить запрос'

const CODE_BY_STATUS: Record<number, string> = {
  400: 'invalid_argument',
  401: 'unauthorized',
  403: 'forbidden',
  404: 'not_found',
  409: 'conflict',
  429: 'rate_limited',
  413: 'payload_too_large',
  422: 'failed_precondition',
}

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null

const isApiProblem = (v: unknown): v is ApiProblem =>
  isRecord(v) &&
  typeof v.status === 'number' &&
  typeof v.code === 'string' &&
  typeof v.message === 'string'

// A plain ApiProblem is thrown on purpose: it is the error type of the query and mutation hooks.
export const rethrow = (e: unknown): never => {
  // oxlint-disable-next-line typescript/only-throw-error
  throw toApiProblem(e)
}

// Any 5xx is "unavailable", whatever code the body carries; below that the body's own code wins.
const codeOf = (error: unknown, status: number): string => {
  if (status >= 500) {
    return 'unavailable'
  }
  if (isRecord(error) && typeof error.code === 'string') {
    return error.code
  }
  return CODE_BY_STATUS[status] ?? 'unknown'
}

const fieldOf = (error: unknown): string | undefined =>
  isRecord(error) && isRecord(error.details) && typeof error.details.field === 'string'
    ? error.details.field
    : undefined

export function toApiProblem(error: unknown, status = 0, retryAfter?: string | null): ApiProblem {
  if (isApiProblem(error)) {
    return error
  }
  if (status === 0) {
    return { status, code: 'network', message: MESSAGES.network ?? FALLBACK }
  }
  if (status === 429) {
    return rateLimited(retryAfter)
  }
  const code = codeOf(error, status)
  const field = fieldOf(error)
  return { status, code, message: MESSAGES[code] ?? FALLBACK, ...(field && { field }) }
}

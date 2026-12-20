export const PAGE_SIZE = 10
export const MIN_SEARCH_CHARS = 3

const length = (text: string) => Array.from(text.trim()).length

/** The query sent to the server: a search shorter than the minimum is treated as no search. */
export const searchQuery = (text: string) => (length(text) >= MIN_SEARCH_CHARS ? text.trim() : '')

/** How many more characters the search needs; 0 for an empty or long enough query. */
export const missingChars = (text: string) => {
  const n = length(text)
  return n > 0 && n < MIN_SEARCH_CHARS ? MIN_SEARCH_CHARS - n : 0
}

const noun = new Intl.PluralRules('ru')

/** Hint under a search field; `scope` completes «Ищет среди всех …». */
export function searchHint(text: string, scope: string) {
  const n = missingChars(text)
  return n > 0
    ? `Введите ещё ${n} ${noun.select(n) === 'one' ? 'символ' : 'символа'}: поиск начинается с ${MIN_SEARCH_CHARS}.`
    : `Ищет среди всех ${scope}, от ${MIN_SEARCH_CHARS} символов.`
}

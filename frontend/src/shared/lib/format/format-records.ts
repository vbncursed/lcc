import { formatInteger } from './format-number'

const plural = new Intl.PluralRules('ru')
const RECORDS: Record<string, string> = { one: 'запись', many: 'записей' }

/** «1 284 записи» for the header of a card with a table. */
export const formatRecords = (n: number) =>
  `${formatInteger(n)} ${RECORDS[plural.select(n)] ?? 'записи'}`

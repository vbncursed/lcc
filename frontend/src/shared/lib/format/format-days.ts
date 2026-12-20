const plural = new Intl.PluralRules('ru')
const DAYS: Record<string, string> = { one: 'день', few: 'дня', many: 'дней' }

/** «1 день», «2 дня», «90 дней», «21 день» with a non-breaking space. */
export const formatDays = (n: number) => `${n} ${DAYS[plural.select(n)] ?? 'дня'}`

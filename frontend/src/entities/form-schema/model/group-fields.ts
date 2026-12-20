import type { FormSchema, Section } from './types'

const NUMBER_PREFIX = /^(\d+)\.\s*/
const ACRONYMS = new Set(['ПАТ', 'ГПАТ', 'ЖПАТ', 'СМР', 'МТР', 'СЖЦ', 'ММГ', 'CAPEX', 'OPEX'])
// The book spells CAPEX with Cyrillic lookalikes.
const LOOKALIKES: Record<string, string> = { САРЕХ: 'CAPEX' }

const softenWord = (word: string) => {
  if (word.length < 2 || word !== word.toUpperCase() || word === word.toLowerCase()) {
    return word
  }
  const fixed = LOOKALIKES[word] ?? word
  return ACRONYMS.has(fixed) ? fixed : fixed.toLowerCase()
}

/**
 * Display title: the API sends ALL CAPS, the design wants sentence case.
 * Mixed-case words stay as they are.
 */
export function sentenceCaseTitle(title: string): string {
  const m = /^(\d+\.\s*)?(.*)$/s.exec(title)
  const prefix = m?.[1] ?? ''
  const text = (m?.[2] ?? '').replaceAll(/[\p{L}]+/gu, softenWord)
  return prefix + text.charAt(0).toUpperCase() + text.slice(1)
}

export function groupFields(schema: FormSchema): Section[] {
  const sections = new Map<string, Section>()
  for (const field of schema.fields) {
    const section = sections.get(field.group) ?? {
      group: field.group,
      id: NUMBER_PREFIX.exec(field.group)?.[1] ?? '',
      title: sentenceCaseTitle(field.group.replace(NUMBER_PREFIX, '')),
      fields: [],
    }
    section.fields.push(field)
    sections.set(field.group, section)
  }
  return [...sections.values()]
}

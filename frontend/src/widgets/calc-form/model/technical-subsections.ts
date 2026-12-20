import { useState } from 'react'

import type { FormField } from '@/entities/form-schema'

const GROUPS = [
  {
    title: 'Основные характеристики',
    ids: [
      'p22',
      'p23',
      'p24',
      'p25',
      'p26',
      'p27',
      'p28',
      'p29',
      'p30',
      'p31',
      'p32',
      'p33',
      'p34',
      'p35',
    ],
  },
  { title: 'Дополнительные характеристики', ids: ['p37', 'p38', 'p39', 'p40', 'p41'] },
  { title: 'Настройки для подземного способа прокладки', ids: ['p43', 'p44', 'p45', 'p46'] },
  {
    title: 'Настройки для переходов через препятствия',
    ids: ['p48', 'p49', 'p50', 'p51', 'p52', 'p53'],
  },
  { title: 'Настройки стальной трубы для сравнения вариантов ГПАТ/сталь', ids: ['p55', 'p56'] },
]

export const DEFAULT_SUBSECTION = 'Основные характеристики'
const OTHER = 'Другие характеристики'

export function technicalSubsection(id: string) {
  return GROUPS.find((group) => group.ids.includes(id))?.title ?? OTHER
}

export function groupTechnicalFields(fields: FormField[]) {
  return [...GROUPS.map((group) => group.title), OTHER]
    .map((title) => ({
      title,
      fields: fields.filter((field) => technicalSubsection(field.id) === title),
    }))
    .filter((group) => group.fields.length > 0)
}

export function useTechnicalSubsections() {
  const [openSubsections, setOpenSubsections] = useState<string[]>([DEFAULT_SUBSECTION])
  const resetSubsections = () => setOpenSubsections([DEFAULT_SUBSECTION])
  const revealSubsection = (id: string) => {
    const target = technicalSubsection(id)
    setOpenSubsections((previous) => (previous.includes(target) ? previous : [...previous, target]))
  }
  const toggleSubsection = (title: string) =>
    setOpenSubsections((previous) =>
      previous.includes(title) ? previous.filter((item) => item !== title) : [...previous, title],
    )
  return { openSubsections, resetSubsections, revealSubsection, toggleSubsection }
}

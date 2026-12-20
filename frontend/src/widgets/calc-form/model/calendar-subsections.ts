import { useState } from 'react'

import type { FormField } from '@/entities/form-schema'

const GROUPS = [
  {
    title: 'Настройки ПАТ',
    ids: ['p106', 'p108', 'p109', 'p112', 'p113', 'p114', 'p115', 'p116', 'p117'],
  },
  { title: 'Настройки стали', ids: ['p119', 'p121', 'p122', 'p125', 'p126'] },
]
const OTHER = 'Другие настройки'

export function calendarSubsection(id: string) {
  return GROUPS.find((group) => group.ids.includes(id))?.title ?? OTHER
}

export function groupCalendarFields(fields: FormField[]) {
  return [...GROUPS.map((group) => group.title), OTHER]
    .map((title) => ({
      title,
      fields: fields.filter((field) => calendarSubsection(field.id) === title),
    }))
    .filter((group) => group.fields.length > 0)
}

export function useCalendarSubsections() {
  const [openCalendar, setOpenCalendar] = useState<string[]>([])
  const revealCalendar = (id: string) => {
    const title = calendarSubsection(id)
    setOpenCalendar((previous) => (previous.includes(title) ? previous : [...previous, title]))
  }
  const toggleCalendar = (title: string) =>
    setOpenCalendar((previous) =>
      previous.includes(title) ? previous.filter((item) => item !== title) : [...previous, title],
    )
  return { openCalendar, revealCalendar, toggleCalendar }
}

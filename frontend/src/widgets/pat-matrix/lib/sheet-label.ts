import type { SheetDto } from '@/shared/api'

const SHEET_LABELS: Record<string, string> = {
  media: '1 Среды',
  regions: '2 Регионы',
  requirements: '3 Требования',
  characteristics: '4 Характеристики',
  scope: '5 Объекты',
  company: '6 Требования Компании',
}

export const sheetLabel = (sheet: SheetDto) => SHEET_LABELS[sheet.id] ?? (sheet.title || sheet.id)

import type { ToneDto } from '@/shared/api'

export const TONE_ICON_PATH: Record<ToneDto, string> = {
  good: 'M4 10.5l4 4 8-9',
  conditional: 'M10 3l8 14H2zM10 8v4M10 14.5v.5',
  bad: 'M5 5l10 10M15 5L5 15',
}

export const TONE_BG: Record<ToneDto, string> = {
  good: 'bg-tone-good-bg',
  conditional: 'bg-tone-conditional-bg',
  bad: 'bg-tone-bad-bg',
}

export const TONE_FG: Record<ToneDto, string> = {
  good: 'text-tone-good-ic',
  conditional: 'text-tone-conditional-ic',
  bad: 'text-tone-bad-ic',
}

import type { ChangeEvent } from 'react'

import type { FormField } from '@/entities/form-schema'

import { displayNumber } from '@/entities/form-schema'

const INTEGER_FIELDS = new Set(['p48', 'p50', 'p52'])

export function formatInput(field: FormField, value: string) {
  if (field.kind !== 'number') {
    return value
  }
  if (field.mode === 'series') {
    return value
      .split(',')
      .map((cell) => {
        const trimmed = cell.trim()
        return /\.\d{3,}$/.test(trimmed) ? trimmed : displayNumber(trimmed, false, '.')
      })
      .join(', ')
  }
  return /[.,]\d{3,}$/.test(value) ? value : displayNumber(value)
}

function groupInputCell(value: string, series: boolean) {
  const match = /^(\s*-?)([\d \u00a0\u202f]*)(.*)$/.exec(value)
  if (!match) {
    return value
  }
  const [, prefix = '', digits = '', rest = ''] = match
  if (rest && !(series ? /^\.\d*$/.test(rest) : /^[.,]\d*$/.test(rest))) {
    return value
  }
  const sign = series ? prefix : prefix.replaceAll(/[ \u00a0\u202f]/g, '')
  return `${sign}${digits.replaceAll(/[ \u00a0\u202f]/g, '').replaceAll(/\B(?=(\d{3})+(?!\d))/g, ' ')}${rest}`
}

export function maskInput(field: FormField, value: string) {
  if (field.kind !== 'number') {
    return value
  }
  return field.mode === 'series'
    ? value
        .split(',')
        .map((cell) => groupInputCell(cell, true))
        .join(',')
    : groupInputCell(value, false)
}

function validInput(value: string, series: boolean) {
  const cell = /^-?\d*(?:[.,]\d{0,2})?$/
  return series
    ? value.split(',').every((part) => /^\s*-?\d*(?:\.\d{0,2})?$/.test(part))
    : cell.test(value)
}

function editRange(old: string, next: string, caret: number) {
  let start = 0
  while (start < old.length && start < caret && old[start] === next[start]) {
    start += 1
  }
  let end = 0
  while (
    end < old.length - start &&
    end < next.length - caret &&
    old[old.length - 1 - end] === next[next.length - 1 - end]
  ) {
    end += 1
  }
  return { start, end }
}

function filterEdit(
  field: FormField,
  input: HTMLInputElement,
  previous: string,
  inputType: string,
) {
  const series = field.mode === 'series'
  const integer = INTEGER_FIELDS.has(field.id)
  const clean = (value: string) =>
    series
      ? value.replaceAll(/(?<=\d)[ \u00a0\u202f](?=\d)/g, '')
      : value.replaceAll(/[ \u00a0\u202f]/g, '')
  const old = clean(previous)
  const next = clean(input.value)
  const caret = clean(input.value.slice(0, input.selectionStart ?? input.value.length)).length
  const { start, end } = editRange(old, next, caret)
  const inserted = next.slice(start, next.length - end)
  if (integer && inputType === 'insertFromPaste' && /[.,]/.test(inserted)) {
    input.value = previous
    input.setSelectionRange(start, start)
    return
  }
  let accepted = ''
  const suffix = old.slice(old.length - end)
  for (const char of inserted) {
    const candidate = old.slice(0, start) + accepted + char + suffix
    if (validInput(candidate, series)) {
      accepted += char
    }
  }
  input.value = old.slice(0, start) + accepted + suffix
  input.setSelectionRange(start + accepted.length, start + accepted.length)
}

function applyMask(field: FormField, input: HTMLInputElement, previous: string, inputType: string) {
  filterEdit(field, input, previous, inputType)
  const beforeCaret = input.value.slice(0, input.selectionStart ?? input.value.length)
  let digitsBeforeCaret = 0
  for (let index = 0; index < beforeCaret.length; index += 1) {
    if (!groupingSpace(input.value, index)) {
      digitsBeforeCaret += 1
    }
  }
  const value = maskInput(field, input.value)
  let caret = 0
  let passed = 0
  while (caret < value.length && passed < digitsBeforeCaret) {
    if (!groupingSpace(value, caret)) {
      passed += 1
    }
    caret += 1
  }
  input.value = value
  input.setSelectionRange(caret, caret)
  return value
}

function groupingSpace(value: string, index: number) {
  return (
    /\d/.test(value[index - 1] ?? '') &&
    /[ \u00a0\u202f]/.test(value[index] ?? '') &&
    /\d/.test(value[index + 1] ?? '')
  )
}

function removeDeletedSeparator(input: HTMLInputElement, previous: string, inputType: string) {
  const caret = input.selectionStart
  if (
    caret === null ||
    !['deleteContentBackward', 'deleteContentForward'].includes(inputType) ||
    !groupingSpace(previous, caret) ||
    previous.slice(0, caret) + previous.slice(caret + 1) !== input.value
  ) {
    return
  }
  const index = inputType === 'deleteContentBackward' ? caret - 1 : caret
  input.value = input.value.slice(0, index) + input.value.slice(index + 1)
  input.setSelectionRange(index, index)
}

export function editedValue(
  field: FormField,
  event: ChangeEvent<HTMLInputElement>,
  previous: string,
) {
  if (field.kind !== 'number') {
    return event.target.value
  }
  const inputType = 'inputType' in event.nativeEvent ? String(event.nativeEvent.inputType) : ''
  removeDeletedSeparator(event.target, previous, inputType)
  return applyMask(field, event.target, previous, inputType)
}

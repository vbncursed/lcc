import type { FormFieldDto, FormSchemaBody } from '@/shared/api'

export type FormField = FormFieldDto & { number_format?: 'number' | 'percent' | 'unknown' | null }
export type FormSchema = Omit<FormSchemaBody, 'fields'> & { fields: FormField[] }
export type FieldValues = Readonly<Record<string, string | string[] | undefined>>
export type Payload = Record<string, string | string[]>
export type Section = {
  group: string
  id: string
  title: string
  fields: FormField[]
}

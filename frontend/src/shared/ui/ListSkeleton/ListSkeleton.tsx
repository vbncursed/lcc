import { PAGE_SIZE } from '@/shared/lib'

/** Placeholder for one page of a list; as tall as the real rows, so the layout does not jump. */
export function ListSkeleton({ label }: { label: string }) {
  return (
    <output className="flex flex-col gap-2.5 text-sm text-muted">
      {label}
      {Array.from({ length: PAGE_SIZE }, (_, i) => (
        <span key={i} className="h-11 w-full rounded-control bg-header-columns" />
      ))}
    </output>
  )
}

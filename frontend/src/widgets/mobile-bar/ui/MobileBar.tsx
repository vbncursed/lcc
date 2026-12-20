import type { ReactNode } from 'react'

import { MatrixButton } from '@/features/matrix-open'
import { Tabs } from '@/shared/ui'

import { MOBILE_PREFIX, type MobileTab } from '../lib/pane-props'

const TABS = [
  { id: 'data', label: 'Данные' },
  { id: 'result', label: 'Результат' },
]

export const MOBILE_BAR_BUTTON = 'h-auto min-h-11 flex-1 py-2 whitespace-normal'

type MobileBarProps = {
  tab: MobileTab
  onTabChange: (tab: MobileTab) => void
  main: ReactNode
  glossary: ReactNode
}

export function MobileBar({ tab, onTabChange, main, glossary }: MobileBarProps) {
  return (
    <div
      className={[
        'sticky bottom-0 z-10 border-t border-border bg-card pt-2',
        'pb-[env(safe-area-inset-bottom)]',
      ].join(' ')}
    >
      <div className="mb-2 flex gap-2 px-4">
        <MatrixButton className={MOBILE_BAR_BUTTON} />
        {main}
      </div>
      <div className="mb-2 flex px-4">{glossary}</div>
      <Tabs
        items={TABS}
        value={tab}
        idPrefix={MOBILE_PREFIX}
        onChange={(id) => onTabChange(id === 'result' ? 'result' : 'data')}
      />
    </div>
  )
}

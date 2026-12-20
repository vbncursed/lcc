import { panelId, tabId } from '@/shared/ui'

export type MobileTab = 'data' | 'result'

export const MOBILE_PREFIX = 'calc'

export const mobilePaneProps = (tab: MobileTab, current: MobileTab, phone: boolean) =>
  phone
    ? ({
        id: panelId(MOBILE_PREFIX, tab),
        role: 'tabpanel',
        'aria-labelledby': tabId(MOBILE_PREFIX, tab),
        hidden: tab !== current,
      } as const)
    : {}

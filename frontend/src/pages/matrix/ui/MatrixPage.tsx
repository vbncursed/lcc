import { useState, type ReactNode } from 'react'
import { useNavigate } from 'react-router'

import type { MatrixDto } from '@/shared/api'

import { usePatMatrix } from '@/entities/pat-matrix'
import { formatDate, useIsPhone } from '@/shared/lib'
import { Banner, Button, Card, panelId, tabId, Tabs } from '@/shared/ui'
import { AppHeader } from '@/widgets/app-header'
import { MatrixSheetView, sheetLabel } from '@/widgets/pat-matrix'

const PREFIX = 'matrix'
const NOT_LOADED = 422

function Skeleton() {
  return (
    <output className="flex flex-col gap-3">
      <span className="text-xs leading-4 text-muted">Загружаем матрицу…</span>
      <span className="h-4 w-3/5 animate-pulse rounded-lg bg-zebra motion-reduce:animate-none" />
      <span className="h-11 w-full animate-pulse rounded-lg bg-zebra motion-reduce:animate-none" />
      <span className="h-11 w-full animate-pulse rounded-lg bg-zebra motion-reduce:animate-none" />
      <span className="h-11 w-5/6 animate-pulse rounded-lg bg-zebra motion-reduce:animate-none" />
    </output>
  )
}

const PAGE_TITLE = 'Матрица применения ПАТ'

function Frame({ children, bodyClassName }: { children: ReactNode; bodyClassName?: string }) {
  return (
    <Card>
      <Card.Body className={bodyClassName}>{children}</Card.Body>
    </Card>
  )
}

type NoticeProps = { title: string; text: string; action: ReactNode }

function Notice({ title, text, action }: NoticeProps) {
  return (
    <Frame bodyClassName="flex flex-col items-center gap-3 px-4 py-8 text-center">
      <strong>{title}</strong>
      <span className="text-muted">{text}</span>
      {action}
    </Frame>
  )
}

type LoadedProps = { matrix: MatrixDto; backButton: ReactNode }

function Loaded({ matrix, backButton }: LoadedProps) {
  const [selected, setSelected] = useState(matrix.sheets[0]?.id ?? '')
  const sheet = matrix.sheets.find((s) => s.id === selected) ?? matrix.sheets[0]
  if (!sheet) {
    return <Notice title="Матрица пуста" text="В матрице нет листов." action={backButton} />
  }
  return (
    <Card>
      <Card.Head as="h2" align="start">
        {sheet.title || sheetLabel(sheet)}
      </Card.Head>
      <Tabs
        variant="pills"
        items={matrix.sheets.map((s) => ({ id: s.id, label: sheetLabel(s) }))}
        value={sheet.id}
        onChange={setSelected}
        idPrefix={PREFIX}
        label="Листы матрицы"
      />
      <div role="tabpanel" id={panelId(PREFIX, sheet.id)} aria-labelledby={tabId(PREFIX, sheet.id)}>
        <MatrixSheetView key={sheet.id} sheet={sheet} />
      </div>
      <p className="px-4 pt-2 pb-4 text-xs leading-4 wrap-anywhere text-muted">
        Источник: {matrix.source}, обновлена {formatDate(matrix.updated_at)}
      </p>
    </Card>
  )
}

type MatrixQuery = ReturnType<typeof usePatMatrix>

const isNotLoaded = (matrix: MatrixQuery) => matrix.error?.status === NOT_LOADED

// These states carry their own button inside the card.
const ownsBackButton = (matrix: MatrixQuery) =>
  isNotLoaded(matrix) || matrix.data?.sheets.length === 0

function Content({ matrix, backButton }: { matrix: MatrixQuery; backButton: ReactNode }) {
  if (matrix.data) {
    return <Loaded matrix={matrix.data} backButton={backButton} />
  }
  if (isNotLoaded(matrix)) {
    return (
      <Notice
        title="Матрица не загружена"
        text="Администратор ещё не загрузил данные. Калькулятор работает как обычно."
        action={backButton}
      />
    )
  }
  if (matrix.isError) {
    return (
      <Frame>
        <Banner onRetry={() => void matrix.refetch()}>
          Не удалось загрузить матрицу. Проверьте соединение и повторите.
        </Banner>
      </Frame>
    )
  }
  return (
    <Frame>
      <Skeleton />
    </Frame>
  )
}

export function MatrixPage() {
  const navigate = useNavigate()
  const phone = useIsPhone()
  const matrix = usePatMatrix()
  const hasOwnButton = ownsBackButton(matrix)
  const toCalculator = () => void navigate('/')
  const backButton = (
    <Button size="touch" onClick={toCalculator} className={phone ? 'w-full' : undefined}>
      К калькулятору
    </Button>
  )

  return (
    <div className="flex min-h-dvh flex-col bg-page">
      <AppHeader />
      <main
        className={[
          'mx-auto flex w-full max-w-[1440px] min-w-0 flex-1 flex-col gap-4 px-6 pb-6 max-md:px-4',
        ].join(' ')}
      >
        <div className="flex items-center justify-between gap-4">
          <h1 className="text-[22px] leading-7 font-semibold">{PAGE_TITLE}</h1>
          {!phone && !hasOwnButton && backButton}
        </div>
        <Content matrix={matrix} backButton={backButton} />
      </main>
      {phone && !hasOwnButton && (
        <nav
          aria-label="Разделы"
          className={[
            'sticky bottom-0 z-10 border-t border-border bg-card px-4 pt-2',
            'pb-[max(0.5rem,env(safe-area-inset-bottom))]',
          ].join(' ')}
        >
          {backButton}
        </nav>
      )}
    </div>
  )
}

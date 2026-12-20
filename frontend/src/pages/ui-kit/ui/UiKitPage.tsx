import { useRef, useState, type ReactNode } from 'react'

import { formatInteger, formatSigned, type Theme } from '@/shared/lib'
import {
  Banner,
  Button,
  Card,
  ComparisonBars,
  DataTable,
  Dropdown,
  Logo,
  Modal,
  PasswordField,
  type PasswordFieldHandle,
  SectionAccordion,
  Tabs,
  TextField,
  ThemeButton,
  Vsep,
} from '@/shared/ui'

const SAMPLES = ['kd7Hm2-xQ9pTz-w4RvNb', 'Tn3Wc8-bY5eFg-j6KsLd']

function GeneratedPasswordDemo() {
  const field = useRef<PasswordFieldHandle>(null)
  const [count, setCount] = useState(0)
  return (
    <div className="flex flex-col gap-2">
      <PasswordField
        controlRef={field}
        label="Сгенерированный пароль"
        autoComplete="new-password"
        value={count ? SAMPLES[count % SAMPLES.length] : ''}
        readOnly
      />
      <Button
        onClick={() => {
          setCount(count + 1)
          field.current?.reveal()
        }}
      >
        Сгенерировать
      </Button>
    </div>
  )
}

type Row = {
  id: string
  name: string
  gpat: number | null
  steel: number | null
  diff: number | null
}

// Only CAPEX and LCC have known example values; the rest render as an em dash.
const ROWS: Row[] = [
  { id: 'capex', name: 'CAPEX', gpat: 51654, steel: 55608, diff: -3954 },
  { id: 'capex_smr', name: 'в том числе СМР', gpat: null, steel: null, diff: null },
  { id: 'capex_mtr', name: 'в том числе МТР', gpat: null, steel: null, diff: null },
  { id: 'opex', name: 'OPEX', gpat: null, steel: null, diff: null },
  { id: 'other_expenses', name: 'Прочие расходы', gpat: null, steel: null, diff: null },
  { id: 'other_income', name: 'Прочие доходы', gpat: null, steel: null, diff: null },
  { id: 'taxes', name: 'Налоги', gpat: null, steel: null, diff: null },
  { id: 'profit_payments', name: 'Платежи из прибыли', gpat: null, steel: null, diff: null },
  { id: 'lcc', name: 'СЖЦ', gpat: 139267, steel: 159421, diff: -20154 },
  { id: 'lcc_d', name: 'СЖЦ дисконтированная', gpat: null, steel: null, diff: null },
]

const COLUMNS = [
  { key: 'name', header: 'Показатель' },
  { key: 'gpat', header: 'ГПАТ', align: 'end', render: (r: Row) => formatInteger(r.gpat) },
  { key: 'steel', header: 'Сталь', align: 'end', render: (r: Row) => formatInteger(r.steel) },
  { key: 'diff', header: 'Разница', align: 'end', render: (r: Row) => formatSigned(r.diff) },
] as const

const REGIONS = [
  { value: 'Томская область 70 Каргасокский р-н' },
  { value: 'ХМАО 86 (2 ценовая зона) г. Сургут' },
] as const

const TABS = [
  { id: 'data', label: 'Данные' },
  { id: 'result', label: 'Результат' },
]

function Demo({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-3">
      <h3 className="text-sm font-semibold text-muted">{name}</h3>
      {children}
    </section>
  )
}

function MiscDemos() {
  return (
    <>
      <Demo name="Banner">
        <Banner>Расчёт невозможен для этих данных. Проверьте значения и повторите.</Banner>
      </Demo>
      <Demo name="Card">
        <Card>
          <Card.Head aside="ГПАТ">Результат расчёта</Card.Head>
          <Card.Body>Сравнение вариантов</Card.Body>
        </Card>
      </Demo>
      <Demo name="Vsep">
        <div className="flex h-6 items-center gap-3">
          <span>ГПАТ</span>
          <Vsep />
          <span>Сталь</span>
        </div>
      </Demo>
      <Demo name="Logo">
        <Logo />
      </Demo>
    </>
  )
}

function DataDemos() {
  return (
    <>
      <Demo name="DataTable">
        <Card>
          <DataTable
            caption="Показатели СЖЦ"
            columns={COLUMNS}
            rows={ROWS}
            rowKey={(r) => r.id}
            selectedKey="lcc"
          />
        </Card>
      </Demo>
      <Demo name="ComparisonBars">
        <ComparisonBars
          items={[
            { label: 'ГПАТ', value: 139267, tone: 'accent' },
            { label: 'Сталь', value: 159421, tone: 'muted' },
          ]}
        />
      </Demo>
      <Demo name="SectionAccordion">
        <SectionAccordion title="Транспортируемая среда" count={3} defaultOpen>
          <div className="flex flex-col gap-3">
            <TextField label="Транспортируемая среда" defaultValue="Нефть" />
            <TextField label="Давление, атм" defaultValue="64" />
            <TextField label="Диаметр, мм" defaultValue="219" />
          </div>
        </SectionAccordion>
      </Demo>
    </>
  )
}

function Panel({ theme }: { theme: Theme }) {
  const [region, setRegion] = useState<string | null>(null)
  const [tab, setTab] = useState('data')
  const [shown, setShown] = useState<Theme>(theme)

  return (
    <div
      data-theme={theme}
      data-testid={`panel-${theme}`}
      className="flex flex-col gap-6 rounded-card border border-border bg-page p-4 text-text"
    >
      <Demo name="Button">
        <div className="flex flex-wrap gap-3">
          <Button>Рассчитать</Button>
          <Button size="touch">Скачать Excel</Button>
          <Button disabled>Сбросить</Button>
        </div>
      </Demo>
      <Demo name="TextField">
        <TextField label="Давление, атм" hint="Число от 1 до 100" defaultValue="64" />
        <TextField label="Температура, °C" error="Введите число" defaultValue="abc" />
      </Demo>
      <Demo name="PasswordField">
        <PasswordField
          label="Пароль"
          autoComplete="current-password"
          defaultValue="demo-password"
        />
        <PasswordField
          label="Новый пароль"
          autoComplete="new-password"
          hint="Не короче 8 символов"
          defaultValue="demo-password"
          defaultRevealed
        />
        <GeneratedPasswordDemo />
      </Demo>
      <MiscDemos />
      <Demo name="ThemeButton">
        <ThemeButton
          theme={shown}
          onToggle={() => setShown(shown === 'light' ? 'dark' : 'light')}
        />
      </Demo>
      <Demo name="Dropdown">
        <Dropdown
          label="Регион строительства"
          value={region}
          options={REGIONS}
          onChange={setRegion}
        />
      </Demo>
      <DataDemos />
      <Demo name="Tabs">
        <Tabs items={TABS} value={tab} onChange={setTab} />
      </Demo>
    </div>
  )
}

function ModalDemo() {
  const [open, setOpen] = useState(false)
  return (
    <>
      <Button onClick={() => setOpen(true)}>Открыть окно</Button>
      <Modal
        open={open}
        onClose={() => setOpen(false)}
        title="Пример окна"
        footer={
          <>
            <Button size="touch" onClick={() => setOpen(false)}>
              Отмена
            </Button>
            <Button size="touch" onClick={() => setOpen(false)}>
              Готово
            </Button>
          </>
        }
      >
        <TextField label="Название сценария" defaultValue="Базовый" />
        <p className="text-sm leading-5">Окно закрывается по Escape, крестику и клику по фону.</p>
      </Modal>
    </>
  )
}

export function UiKitPage() {
  return (
    <main className="mx-auto flex max-w-7xl flex-col gap-6 p-4">
      <div className="flex items-center justify-between gap-3">
        <h1 className="text-xl font-semibold">Галерея компонентов</h1>
        <ModalDemo />
      </div>
      <div className="grid gap-6 lg:grid-cols-2">
        <Panel theme="light" />
        <Panel theme="dark" />
      </div>
    </main>
  )
}

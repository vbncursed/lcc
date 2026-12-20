import { useState } from 'react'

import { Button, Modal } from '@/shared/ui'

const TERMS = [
  ['СМ', 'Стоимостная модель'],
  ['ММГ', 'Многолетнемерзлые грунты'],
  ['ПАТ', 'Полимерно-армированная труба'],
  ['ГПАТ', 'Гибкая полимерно-армированная труба'],
  ['МТР', 'Материально-технические ресурсы'],
  ['СМР', 'Строительно-монтажные работы'],
  ['СЖЦ', 'Стоимость жизненного цикла (LCC, TCO)'],
  ['ОПИ', 'Опытно-промышленные испытания'],
  ['ПГС', 'Песчано-гравийная смесь'],
  ['ППУ', 'Пенополиуретан (утеплитель)'],
  ['НДС', 'Налог на добавленную стоимость'],
  ['ТЗР', 'Транспортно-заготовительные расходы'],
  ['КУ', 'Крановый узел (запорный узел)'],
  ['СОД', 'Средства очистки и диагностики'],
  ['ДТ', 'Дополнительный транспорт'],
  ['ПБ', 'Промышленная безопасность'],
  ['АУР', 'Административно-управленческие расходы'],
  ['НТН', 'Независимый технический надзор'],
  ['ПИР', 'Проектно-изыскательские работы'],
  ['ЗУР', 'Землеустроительные работы'],
  ['КБД', 'Комплекс бесконтактной диагностики'],
] as const

export function GlossaryButton({ className }: { className?: string }) {
  const [open, setOpen] = useState(false)

  return (
    <>
      <Button size="touch" className={className} onClick={() => setOpen(true)}>
        Глоссарий терминов
      </Button>
      <Modal open={open} onClose={() => setOpen(false)} title="Глоссарий терминов" size="lg">
        {/* oxlint-disable jsx-a11y/no-noninteractive-tabindex -- Enables keyboard scrolling of the long glossary. */}
        <dl
          aria-label="Список терминов"
          tabIndex={0}
          className="min-w-0 text-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-field-border-active"
        >
          {/* oxlint-enable jsx-a11y/no-noninteractive-tabindex */}
          {TERMS.map(([abbreviation, term]) => (
            <div
              key={abbreviation}
              className="grid grid-cols-[4rem_minmax(0,1fr)] gap-3 border-b border-border last:border-0"
            >
              <dt className="border-r border-border py-2 font-semibold">{abbreviation}</dt>
              <dd className="min-w-0 py-2 [overflow-wrap:anywhere]">{term}</dd>
            </div>
          ))}
        </dl>
      </Modal>
    </>
  )
}

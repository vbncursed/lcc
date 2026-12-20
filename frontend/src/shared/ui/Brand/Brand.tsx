import { Logo } from '../Logo'
import { Vsep } from '../Vsep'

export const PRODUCT_NAME = 'Модель стоимости жизненного цикла трубопроводов'

export function Brand() {
  return (
    // The name may wrap onto a second line; the actions of the header stay on the first row.
    <div className="flex min-w-0 flex-[1_1_520px] items-center gap-4">
      <Logo />
      <Vsep />
      <p className="min-w-0 cursor-default text-base/[22px] font-semibold text-button-text">
        {PRODUCT_NAME}
      </p>
    </div>
  )
}

export function BrandCaption() {
  return (
    <p className="cursor-default px-4 pb-2 text-sm/5 font-semibold text-button-text">
      {PRODUCT_NAME}
    </p>
  )
}

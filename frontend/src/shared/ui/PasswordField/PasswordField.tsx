import { motion, MotionConfigContext, useAnimate, useReducedMotion } from 'motion/react'
import {
  useEffect,
  useId,
  useImperativeHandle,
  useContext,
  useLayoutEffect,
  useRef,
  useState,
  type InputHTMLAttributes,
  type Ref,
  type RefObject,
} from 'react'

import { EASE_OUT } from '@/shared/lib'

import { TextField } from '../TextField'

type PasswordFieldProps = Omit<InputHTMLAttributes<HTMLInputElement>, 'type' | 'autoComplete'> & {
  label: string
  hint?: string
  error?: string
  describedBy?: string
  autoComplete: 'current-password' | 'new-password'
  defaultRevealed?: boolean
  controlRef?: Ref<PasswordFieldHandle>
}

export type PasswordFieldHandle = { reveal: () => void; hide: () => void }

function inputById(id: string) {
  const el = document.getElementById(id)
  return el instanceof HTMLInputElement ? el : null
}

function useReduced() {
  const policy = useContext(MotionConfigContext).reducedMotion
  const system = useReducedMotion()
  return policy === 'always' || (policy !== 'never' && system === true)
}

const BLINK = { duration: 0.18, ease: 'easeInOut' } as const
const MIDPOINT_MS = (BLINK.duration / 2) * 1000

type RevealToggleProps = {
  revealed: boolean
  inputId: string
  reduced: boolean
  iconRef: RefObject<SVGSVGElement | null>
  onClick: () => void
}

function RevealToggle({ revealed, inputId, reduced, iconRef, onClick }: RevealToggleProps) {
  const draw = { duration: reduced ? 0 : 0.2, ease: EASE_OUT }
  return (
    <motion.button
      type="button"
      aria-pressed={revealed}
      aria-controls={inputId}
      aria-label={revealed ? 'Скрыть пароль' : 'Показать пароль'}
      whileTap={{ scale: 0.95 }}
      transition={{ duration: reduced ? 0 : 0.12 }}
      onClick={onClick}
      className={[
        'relative flex size-9 cursor-pointer items-center justify-center rounded-round',
        'text-muted transition-colors duration-120 before:absolute before:-inset-1',
        "before:content-[''] hover:bg-zebra hover:text-text focus-visible:outline-2",
        'focus-visible:outline-offset-1 focus-visible:outline-field-border-active',
        'aria-pressed:text-link',
      ].join(' ')}
    >
      <svg
        ref={iconRef}
        viewBox="0 0 24 24"
        width="20"
        height="20"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
        overflow="visible"
        aria-hidden="true"
      >
        <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z" />
        <motion.circle
          cx="12"
          cy="12"
          r="3"
          initial={false}
          animate={{ scale: revealed ? 0.6 : 1 }}
          transition={draw}
          style={{ transformBox: 'fill-box', transformOrigin: 'center' }}
        />
        <motion.path
          d="M4 4l16 16"
          initial={false}
          animate={{ pathLength: revealed ? 1 : 0, opacity: revealed ? 1 : 0 }}
          transition={draw}
        />
      </svg>
    </motion.button>
  )
}

const LID = [
  'pointer-events-none absolute inset-px rounded-[calc(var(--radius-control)-1px)]',
  'bg-card',
].join(' ')

type Selection = [number | null, number | null, 'forward' | 'backward' | 'none']

const captureSelection = (inputId: string): Selection | null => {
  const input = inputById(inputId)
  return input
    ? [input.selectionStart, input.selectionEnd, input.selectionDirection ?? 'none']
    : null
}

function usePasswordReveal(
  inputId: string,
  defaultRevealed: boolean,
  controlRef: Ref<PasswordFieldHandle> | undefined,
) {
  const [revealed, setRevealed] = useState(defaultRevealed)
  const [shown, setShown] = useState(defaultRevealed)
  const reduced = useReduced()
  const [iconRef, animateIcon] = useAnimate<SVGSVGElement>()
  const [lidRef, animateLid] = useAnimate<HTMLDivElement>()
  const revealedNow = useRef(revealed)
  const swap = useRef<number>(undefined)
  const selection = useRef<Selection>(null)

  useEffect(() => () => window.clearTimeout(swap.current), [])

  useLayoutEffect(() => {
    const input = inputById(inputId)
    if (input && selection.current) {
      input.setSelectionRange(...selection.current)
      selection.current = null
    }
  })

  const blink = (next: boolean) => {
    window.clearTimeout(swap.current)
    const apply = () => {
      selection.current = captureSelection(inputId)
      setShown(next)
    }
    if (reduced) {
      apply()
      return
    }
    void animateLid(lidRef.current, { scaleY: [0, 1, 0] }, BLINK)
    swap.current = window.setTimeout(apply, MIDPOINT_MS)
  }

  const change = (next: boolean) => {
    revealedNow.current = next
    setRevealed(next)
    blink(next)
    if (!reduced) {
      void animateIcon(iconRef.current, { scaleY: [1, 0.12, 1] }, BLINK)
    }
  }

  useImperativeHandle(controlRef, () => ({
    reveal: () => (revealedNow.current ? blink(true) : change(true)),
    hide: () => revealedNow.current && change(false),
  }))

  return { revealed, shown, reduced, iconRef, lidRef, toggle: () => change(!revealedNow.current) }
}

export function PasswordField({
  defaultRevealed = false,
  id,
  controlRef,
  ...props
}: PasswordFieldProps) {
  const autoId = useId()
  const inputId = id ?? autoId
  const { revealed, shown, reduced, iconRef, lidRef, toggle } = usePasswordReveal(
    inputId,
    defaultRevealed,
    controlRef,
  )

  return (
    <TextField
      {...props}
      id={inputId}
      type={shown ? 'text' : 'password'}
      overlay={
        reduced ? null : (
          <div ref={lidRef} aria-hidden="true" style={{ transform: 'scaleY(0)' }} className={LID} />
        )
      }
      trailing={
        <RevealToggle
          revealed={revealed}
          inputId={inputId}
          reduced={reduced}
          iconRef={iconRef}
          onClick={toggle}
        />
      }
    />
  )
}

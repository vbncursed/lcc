import {
  useEffect,
  useState,
  type ComponentProps,
  type CSSProperties,
  type MouseEvent,
  type SyntheticEvent,
} from 'react'
import { createPortal } from 'react-dom'

import { TextField } from '@/shared/ui'

type Props = Omit<ComponentProps<typeof TextField>, 'value' | 'readOnly'> & {
  id: string
  value: string
}

type Position = { bridge: CSSProperties; tooltip: CSSProperties }

function tooltipPosition(element: HTMLInputElement): Position {
  const rect = element.getBoundingClientRect()
  const width = Math.min(448, window.innerWidth - 16)
  const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8))
  const below = window.innerHeight - rect.bottom - 16
  const above = rect.top - 16
  const bridgeLeft = Math.max(0, Math.min(left, rect.left))
  const bridgeWidth = Math.min(window.innerWidth, Math.max(left + width, rect.right)) - bridgeLeft
  const bottom = below < above
  return {
    bridge: {
      left: bridgeLeft,
      width: bridgeWidth,
      ...(bottom
        ? { bottom: window.innerHeight - rect.top, paddingBottom: 8 }
        : {
            top: rect.bottom,
            paddingTop: 8,
          }),
    },
    tooltip: {
      width,
      marginLeft: left - bridgeLeft,
      maxHeight: Math.max(0, bottom ? above : below),
    },
  }
}

function useTooltipPosition(value: string) {
  const [position, setPosition] = useState<Position>()
  useEffect(() => {
    const close = () => setPosition(undefined)
    window.addEventListener('scroll', close)
    window.addEventListener('resize', close)
    return () => {
      window.removeEventListener('scroll', close)
      window.removeEventListener('resize', close)
    }
  }, [])
  const open = (event: SyntheticEvent<HTMLInputElement>) => {
    const input = event.currentTarget
    setPosition(value && input.scrollWidth > input.clientWidth ? tooltipPosition(input) : undefined)
  }
  const close = () => setPosition(undefined)
  return { position, open, close }
}

function leftTooltip(event: MouseEvent<HTMLInputElement>, tooltipId: string) {
  return (
    document.activeElement !== event.currentTarget &&
    !(
      event.relatedTarget instanceof Node &&
      document.getElementById(`${tooltipId}-bridge`)?.contains(event.relatedTarget)
    )
  )
}

export function ReferenceTextField({ id, value, ...props }: Props) {
  const { position, open, close } = useTooltipPosition(value)
  const tooltipId = `${id}-full-value`
  return (
    <>
      <TextField
        {...props}
        id={id}
        value={value}
        readOnly
        describedBy={position && value ? tooltipId : undefined}
        onMouseEnter={open}
        onMouseLeave={(event) => {
          if (leftTooltip(event, tooltipId)) {
            close()
          }
        }}
        onFocus={open}
        onBlur={close}
        onClick={open}
        onKeyDown={(event) => {
          if (event.key === 'Escape') {
            close()
          }
        }}
      />
      {position &&
        value &&
        createPortal(
          /* oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- hover must remain open over tooltip */
          <div
            id={`${tooltipId}-bridge`}
            style={position.bridge}
            className="fixed z-50"
            onMouseLeave={() => {
              if (document.activeElement !== document.getElementById(id)) {
                close()
              }
            }}
          >
            <div
              id={tooltipId}
              role="tooltip"
              style={position.tooltip}
              className="overflow-auto rounded-control border border-field-border bg-card p-3 text-sm break-words text-text shadow-lg"
            >
              {value}
            </div>
          </div>,
          document.body,
        )}
    </>
  )
}

import type { Download } from '@/entities/download'

import { DownloadFileButton } from '@/features/download-file'
import { formatBytes, formatDateTime, useIsPhone } from '@/shared/lib'
import { DataTable, Email } from '@/shared/ui'

import type { FieldLabel } from '../model/params'

import { ParamsCell } from './ParamsCell'

type Props = { rows: Download[]; fields: ReadonlyMap<number, readonly FieldLabel[]> }

const catalogText = (version: number) => `v${version}`

function DownloadCards({ rows, fields }: Props) {
  return (
    <ul className="m-0 flex list-none flex-col gap-3 p-0">
      {rows.map((d) => (
        <li key={d.id} className="flex flex-col gap-2 rounded-card border border-border p-4">
          <div className="flex flex-wrap justify-between gap-x-3 gap-y-1">
            <strong>
              <Email value={d.userEmail} />
            </strong>
            <span className="text-muted">{formatDateTime(d.createdAt)}</span>
          </div>
          <span className="text-muted">Каталог {catalogText(d.catalogVersion)}</span>
          <ParamsCell params={d.params} email={d.userEmail} fields={fields.get(d.catalogVersion)} />
          <DownloadFileButton download={d} />
        </li>
      ))}
    </ul>
  )
}

function DownloadsGrid({ rows, fields }: Props) {
  return (
    <DataTable
      caption="Журнал выгрузок"
      rows={rows}
      rowKey={(d) => d.id}
      columns={[
        {
          key: 'createdAt',
          header: 'Дата и время',
          render: (d) => <span className="whitespace-nowrap">{formatDateTime(d.createdAt)}</span>,
        },
        {
          key: 'userEmail',
          header: 'Пользователь',
          render: (d) => <Email value={d.userEmail} />,
        },
        {
          key: 'catalogVersion',
          header: 'Версия каталога',
          render: (d) => catalogText(d.catalogVersion),
        },
        {
          key: 'params',
          header: 'Параметры расчёта',
          render: (d) => (
            <ParamsCell
              params={d.params}
              email={d.userEmail}
              fields={fields.get(d.catalogVersion)}
            />
          ),
        },
        {
          key: 'sizeBytes',
          header: 'Размер',
          render: (d) => <span className="whitespace-nowrap">{formatBytes(d.sizeBytes)}</span>,
        },
        { key: 'id', header: 'Файл', render: (d) => <DownloadFileButton download={d} /> },
      ]}
    />
  )
}

export function JournalRows(props: Props) {
  return useIsPhone() ? <DownloadCards {...props} /> : <DownloadsGrid {...props} />
}

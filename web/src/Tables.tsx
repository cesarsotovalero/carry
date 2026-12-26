import type { ReactNode } from 'react'
import type { Report, What } from './engine'
import { day, millions, percent, signed, times } from './format'

function Table({ head, rows, caption }: { head: string[]; rows: ReactNode[][]; caption?: string }) {
  return (
    <div className="scroll">
      <table>
        {caption && <caption>{caption}</caption>}
        <thead>
          <tr>
            {head.map((name) => (
              <th key={name} scope="col">
                {name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map(([first, ...rest], i) => (
            <tr key={i}>
              <th scope="row">{first}</th>
              {rest.map((cell, i) => (
                <td key={i}>{cell}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

export function Investors({ report }: { report: Report }) {
  const all = report.investors.length > 1 ? [...report.investors, report.fee_payers] : report.investors
  return (
    <Table
      head={['Investor', 'Commitment', 'Paid in', 'Received', 'Value', 'Yearly return', 'TVPI', 'DPI']}
      rows={all.map((side) => [
        side.name,
        millions(side.commitment),
        millions(side.paid_in),
        millions(side.received),
        millions(side.value),
        percent(side.irr),
        times(side.tvpi),
        times(side.dpi),
      ])}
    />
  )
}

export function Companies({ report }: { report: Report }) {
  return (
    <Table
      head={['Company', 'Invested', 'Cost left', 'Received', 'Value', 'Yearly return', 'Multiple']}
      rows={(report.deals.length > 1 ? [...report.deals, report.portfolio] : report.deals).map((deal) => [
        deal.name,
        millions(deal.cost),
        millions(deal.cost_left),
        millions(deal.received),
        millions(deal.value),
        percent(deal.irr),
        times(deal.multiple),
      ])}
    />
  )
}

export function Cash({ report }: { report: Report }) {
  const sum = (amounts: number[]) => amounts.reduce((sum, amount) => sum + amount, 0)
  const name = (what: What) => {
    if (what === 'equalisation') return 'Later investors take over their part'
    if (what === 'late_interest') return 'Later investors pay interest to the others'
    if (what === 'clawback') return 'The manager gives back carried interest'
    if ('distribution' in what) return `${report.payments[what.distribution]?.company} pays`
    if (what.call === 'fee') return 'Investors pay the fee'
    if (what.call === 'expense') return 'Investors pay costs of the fund'
    if (what.call === 'interest') return 'Investors pay interest on the credit line'
    return `Investors pay for ${report.deals[what.call.purchase]?.name}`
  }
  return (
    <Table
      head={['Day', 'What happened', 'Investors', 'Manager', 'Paid first by the credit line']}
      rows={report.entries
        .map((entry) => [
          day(entry.date),
          name(entry.what),
          // Money between investors adds up to nothing, so the table shows how much moved.
          entry.what === 'equalisation' || entry.what === 'late_interest'
            ? `${millions(sum(entry.investors.map((amount) => Math.max(0, amount))))} between them`
            : signed(sum(entry.investors)),
          entry.manager ? signed(entry.manager) : '',
          entry.used < entry.date ? day(entry.used) : '',
        ])
        .reverse()}
    />
  )
}

/** What the changed terms do, compared with the fund as it was opened. */
export function Difference({ before, now }: { before: Report; now: Report }) {
  const amounts: [string, (report: Report) => number][] = [
    ['Fees', (r) => r.manager.fees],
    ['Carried interest paid', (r) => r.manager.carry_paid],
    ['Carried interest if everything were sold', (r) => r.manager.carry_earned],
    ['Investors: paid in', (r) => r.investors.reduce((sum, side) => sum + side.paid_in, 0)],
    ['Investors: received', (r) => r.investors.reduce((sum, side) => sum + side.received, 0)],
    ['Investors: value', (r) => r.investors.reduce((sum, side) => sum + side.value, 0)],
  ]
  const [a, b] = [before.fee_payers.irr, now.fee_payers.irr]
  return (
    <Table
      head={['', 'As opened', 'Now', 'Difference']}
      rows={[
        ...amounts.map(([name, of]) => [name, millions(of(before)), millions(of(now)), signed(of(now) - of(before))]),
        [
          'Investors: yearly return',
          percent(a, 2),
          percent(b, 2),
          a === null || b === null ? '' : `${b > a ? '+' : ''}${percent(b - a, 2)}`,
        ],
      ]}
    />
  )
}

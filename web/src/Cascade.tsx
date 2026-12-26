import type { Payment, Report } from './engine'
import { day, millions } from './format'
import { Sentence } from './Sentence'
import { type Part, lines } from './text'

interface Props {
  report: Report
  text: string
  chosen: number
  onChoose: (payment: number) => void
  onChange: (line: number, part: Part, value: string) => void
}

/** One payment on its way down the lines of the waterfall. All widths have the same scale: the whole payment. */
export function Cascade({ report, text, chosen, onChoose, onChange }: Props) {
  const payment = report.payments[chosen]
  const sentences = lines(text, 'waterfall')
  const many = sentences.some((sentence) => sentence.only)
  const free = payment?.free ?? 0
  let gone = 0
  const rows = [
    ...(free ? [{ sentence: null, investors: free, manager: 0 }] : []),
    ...sentences.map((sentence, i) => ({ sentence, ...(payment?.steps[i] ?? { investors: 0, manager: 0 }) })),
  ].map((row, i, all) => {
    const before = gone
    gone += row.investors + row.manager
    const only = row.sentence?.only
    const rest = all.slice(i + 1).filter((later) => later.sentence?.only === only)
    return {
      ...row,
      before,
      /** Whose waterfall starts here. */
      title: many && row.sentence && all[i - 1]?.sentence?.only !== only && (only || 'Everyone else who pays carried interest'),
      moneyLeft: rest.some((later) => later.investors + later.manager > 0),
    }
  })
  const amount = payment?.amount || 1
  const width = (part: number) => `${(part / amount) * 100}%`
  const total = rows.reduce((sum, row) => sum + row.manager, 0)

  return (
    <div className="cascade">
      {payment ? (
        <div className="payment">
          <button type="button" aria-label="Payment before" disabled={chosen === 0} onClick={() => onChoose(chosen - 1)}>
            <Arrow left />
          </button>
          <select aria-label="Payment" value={chosen} onChange={(event) => onChoose(Number(event.target.value))}>
            {report.payments.map((payment, i) => (
              <option key={i} value={i}>
                {title(payment, report.currency)}
              </option>
            ))}
          </select>
          <button
            type="button"
            aria-label="Next payment"
            disabled={chosen === report.payments.length - 1}
            onClick={() => onChoose(chosen + 1)}
          >
            <Arrow />
          </button>
        </div>
      ) : (
        <p className="quiet">No company has paid anything until this day.</p>
      )}
      <div className="row head">
        <span />
        <span className="track">
          <i className="water" style={{ left: 0, right: 0 }} />
        </span>
        <span>Investors</span>
        <span>Manager</span>
      </div>
      {rows.map((row) => {
        const taken = row.investors + row.manager
        return (
          <div className={payment && taken === 0 ? 'row dry' : 'row'} key={row.sentence?.number ?? 'free'}>
            <span className="words">
              {row.title && <strong>{row.title}</strong>}
              {row.sentence ? (
                <Sentence line={row.sentence.text} onChange={(part, value) => onChange(row.sentence.number, part, value)} />
              ) : (
                'Investors without carried interest take their part'
              )}
              {payment && taken === 0 && <small>{row.moneyLeft ? 'Reached before this payment' : 'No money left'}</small>}
            </span>
            <span className="track">
              {row.before < amount && payment && <i className="water" style={{ left: width(row.before), right: 0 }} />}
              {row.investors > 0 && <i className="investors" style={{ left: width(row.before), width: width(row.investors) }} />}
              {row.manager > 0 && (
                <i className="manager" style={{ left: width(row.before + row.investors), width: width(row.manager) }} />
              )}
            </span>
            <span className="amount" data-label="Investors">
              {millions(row.investors) !== '0' && millions(row.investors)}
            </span>
            <span className="amount" data-label="Manager">
              {millions(row.manager) !== '0' && millions(row.manager)}
            </span>
          </div>
        )
      })}
      {payment && (
        <div className="row total">
          <span className="words">Of {millions(payment.amount)} million</span>
          <span className="track">
            <i className="investors" style={{ left: 0, width: width(payment.amount - total) }} />
            {total > 0 && <i className="manager" style={{ left: width(payment.amount - total), width: width(total) }} />}
          </span>
          <span className="amount" data-label="Investors">
            {millions(payment.amount - total)}
          </span>
          <span className="amount" data-label="Manager">
            {millions(total)}
          </span>
        </div>
      )}
    </div>
  )
}

const title = (payment: Payment, currency: string) =>
  `${day(payment.date)}: ${currency} ${millions(payment.amount)} million from ${payment.company}`

const Arrow = ({ left }: { left?: boolean }) => (
  <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
    <path d={left ? 'M10 3 5 8l5 5' : 'm6 3 5 5-5 5'} fill="none" stroke="currentColor" strokeWidth="2" />
  </svg>
)

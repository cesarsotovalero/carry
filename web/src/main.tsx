import '@fontsource-variable/atkinson-hyperlegible-next'
import '@fontsource-variable/besley'
import './style.css'
import { StrictMode, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { Cascade } from './Cascade'
import { Chart } from './Chart'
import { Contract } from './Contract'
import { type Report, example, report as calculate, start, workbook } from './engine'
import { day, days, millions, percent, times } from './format'
import { DateField } from './Sentence'
import { Cash, Companies, Difference, Investors } from './Tables'
import { Terms } from './Terms'
import { type Basis, about, quoted, setBasis, setTier, withoutQuotes } from './text'

const REPOSITORY = 'https://github.com/cesarsotovalero/carry'
const EXAMPLES = { 'eqt-viii': 'EQT VIII', 'nordic-buyout': 'Nordic Buyout I, made up' }

interface Result {
  report: Report
  /** The same fund with the other kind of waterfall. */
  other: Report
}

interface State {
  text: string
  date?: string
  /** The text as it was opened, to compare with. */
  opened: string
  /** The last fund without a mistake. It stays on the page while a mistake is corrected. */
  result: Result
  before: Report
  error: string | null
}

const message = (error: unknown) => (error instanceof Error ? error.message : String(error))

function run(text: string, date?: string): Result {
  const report = calculate(text, date)
  return { report, other: calculate(setBasis(text, report.whole_fund ? 'each deal' : 'the whole fund'), date) }
}

function open(text: string, opened = text): State {
  const result = run(text)
  return { text, opened, result, before: opened === text ? result.report : calculate(opened), error: null }
}

/** The address has the name of an example, or the whole text of a changed fund. */
function initial(): State {
  const hash = decodeURIComponent(location.hash.slice(1))
  if (hash in EXAMPLES || !hash) return open(example(hash || 'eqt-viii'))
  try {
    return open(hash)
  } catch (error) {
    return { ...open(example('eqt-viii')), error: `The fund in this link has a mistake: ${message(error)}` }
  }
}

function save(name: string, content: string | Uint8Array<ArrayBuffer>, type: string) {
  const url = URL.createObjectURL(new Blob([content], { type }))
  Object.assign(document.createElement('a'), { href: url, download: name }).click()
  URL.revokeObjectURL(url)
}

function App() {
  const [state, setState] = useState(initial)
  const { text, date, opened, result, before, error } = state
  const { report, other } = result

  const change = (text: string, date = state.date) =>
    setState((now) => {
      try {
        return { ...now, text, date, result: run(text, date), before: calculate(now.opened, date), error: null }
      } catch (error) {
        return { ...now, text, date, error: message(error) }
      }
    })

  useEffect(() => {
    if (error) return
    const name = Object.keys(EXAMPLES).find((name) => example(name) === text)
    // Browsers limit how often the address may change.
    const wait = setTimeout(() => {
      const hash = name === 'eqt-viii' ? '' : `#${encodeURIComponent(name ?? withoutQuotes(text))}`
      history.replaceState(null, '', location.pathname + hash)
    }, 400)
    return () => clearTimeout(wait)
  }, [text, error])

  const money = (cents: number) => `${report.currency} ${millions(cents)} million`
  const shown = Object.keys(EXAMPLES).find((name) => example(name) === opened)
  return (
    <>
      <header className="top">
        <a className="brand" href="./">
          <img src="./mark.svg" alt="" width="32" height="32" />
          carry
        </a>
        <select
          aria-label="Fund"
          value={shown ?? 'own'}
          onChange={(event) => setState(open(example(event.target.value)))}
        >
          {Object.entries(EXAMPLES).map(([name, title]) => (
            <option key={name} value={name}>
              {title}
            </option>
          ))}
          {!shown && <option value="own">{report.name}</option>}
        </select>
        <nav>
          <button
            type="button"
            className="main"
            disabled={error !== null}
            onClick={() =>
              save(
                `${report.name}.xlsx`,
                workbook(text, date) as Uint8Array<ArrayBuffer>,
                'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
              )
            }
          >
            Download Excel
          </button>
          <a href={REPOSITORY}>Code</a>
        </nav>
      </header>

      {error && (
        <p className="error" role="alert">
          {error[0]?.toUpperCase() + error.slice(1)}.{' '}
          <button type="button" onClick={() => setState(open(opened))}>
            Undo all changes
          </button>
        </p>
      )}

      <main className={error ? 'stale' : undefined}>
        <section className="opening">
          <h1>
            By <DateField label="Until" value={report.date} onChange={(date) => change(text, date)} />, the manager of{' '}
            {report.name} would have received{' '}
            {report.manager.carry_paid > 0 ? `${money(report.manager.carry_paid)} of` : 'no'} carried interest, with a
            waterfall for{' '}
            <select
              aria-label="Waterfall for"
              value={report.whole_fund ? 'the whole fund' : 'each deal'}
              onChange={(event) => change(setBasis(text, event.target.value as Basis))}
            >
              <option>the whole fund</option>
              <option>each deal</option>
            </select>
          </h1>
          <Lead report={report} other={other} money={money} />
          {about(opened)[0] && (
            <p className="quiet">
              {about(opened)[0]} {about(opened).length > 1 && <Jump to="about">Sources and assumptions</Jump>}
              {quoted(opened).length > 0 && <Jump to="contract">What the contract says</Jump>}
            </p>
          )}
          <Carry report={report} other={other} />
        </section>

        <Waterfall report={report} text={text} onChange={change} />

        <section>
          <h2>Change the terms</h2>
          <div className="pair">
            <Terms text={text} onChange={change} />
            <div>
              <h3>What your changes do</h3>
              {text === opened ? (
                <p className="quiet">
                  Change a number, or take a term out. The difference for investors and the manager appears here.
                </p>
              ) : (
                <>
                  <p className="quiet">
                    In {report.currency} million, until {day(report.date)}.{' '}
                    <button type="button" onClick={() => setState(open(opened))}>
                      Undo all changes
                    </button>
                  </p>
                  <Difference before={before} now={report} />
                </>
              )}
            </div>
          </div>
        </section>

        {report.exits.length > 0 && <Exit report={report} other={other} money={money} />}

        <section>
          <h2>What investors have</h2>
          <p className="quiet">In {report.currency} million. The value is what is left after carried interest.</p>
          <Balance report={report} />
          <Investors report={report} />
          <Remarks report={report} />
        </section>

        <section>
          <h2>Companies</h2>
          <p className="quiet">In {report.currency} million, before fees and carried interest.</p>
          <Companies report={report} />
        </section>

        <section>
          <h2>Every payment between investors and the fund</h2>
          <p className="quiet">In {report.currency} million, the last one first. The Excel file has each investor.</p>
          <div className="long">
            <Cash report={report} />
          </div>
        </section>
        <Contract text={opened} file={shown === 'nordic-buyout' ? './nordic-buyout.pdf' : null} />
      </main>

      <Editor text={text} error={error} name={report.name} onChange={change} onOpen={(state) => setState(state)} />

      <footer id="about">
        {about(opened).map((paragraph) => (
          <p key={paragraph}>{paragraph}</p>
        ))}
        <p>
          For research and education. No investment, legal or tax advice, and not connected to any of the companies here.
          Nothing that you type leaves this page.
        </p>
      </footer>
    </>
  )
}

/** A link to a part of the page. The address stays, because it has the fund. */
function Jump({ to, children }: { to: string; children: string }) {
  return (
    <button type="button" className="link" onClick={() => document.getElementById(to)?.scrollIntoView()}>
      {children}
    </button>
  )
}

interface Compared {
  report: Report
  other: Report
}
type Money = { money: (cents: number) => string }

function Lead({ report, other, money }: Compared & Money) {
  const [now, then] = [report.manager, other.manager]
  const basis = other.whole_fund ? 'the whole fund' : 'each deal'
  return (
    <p className="lead">
      With one for {basis}, it would be {then.carry_paid > 0 ? money(then.carry_paid) : 'nothing'}.{' '}
      {!report.ended &&
        (Math.abs(now.carry_earned - then.carry_earned) < 1e7
          ? `If everything were sold that day at its value, both would end at ${money(now.carry_earned)}.`
          : `If everything were sold that day at its value, they would end at ${money(now.carry_earned)} and ${money(then.carry_earned)}.`)}
    </p>
  )
}

const years = (from: string, to: string) => {
  const [first, last] = [Number(from.slice(0, 4)) + 1, Number(to.slice(0, 4))]
  const every = last - first > 12 ? 4 : last - first > 6 ? 2 : 1
  return Array.from({ length: Math.max(0, last - first + 1) }, (_, i) => first + i)
    .filter((year) => (year - last) % every === 0)
    .map((year) => ({ at: days(`${year}-01-01`), text: String(year) }))
}

const showDay = (at: number) => day(new Date(at * 86_400_000).toISOString().slice(0, 10))

function Carry({ report, other }: Compared) {
  const name = (report: Report) => `Paid, waterfall for ${report.whole_fund ? 'the whole fund' : 'each deal'}`
  return (
    <Chart
      title={`Carried interest of ${report.name} over time, in ${report.currency} million`}
      x={report.history.map((moment) => days(moment.date))}
      showX={showDay}
      showY={millions}
      ticks={years(report.first_closing, report.date)}
      series={[
        { name: name(report), values: report.history.map((m) => m.carry_paid), tone: 'manager', area: 'zero', steps: true },
        { name: name(other), values: other.history.map((m) => m.carry_paid), tone: 'compared', steps: true },
        { name: 'If everything were sold', values: report.history.map((m) => m.carry_earned), tone: 'muted' },
      ]}
    />
  )
}

function Waterfall({ report, text, onChange }: { report: Report; text: string; onChange: (text: string) => void }) {
  const [chosen, setChosen] = useState<number | null>(null)
  // The first payment that reaches the manager is the interesting one.
  const interesting = report.payments.findIndex((payment) => payment.steps.some((step) => step.manager > 0))
  const last = report.payments.length - 1
  const payment = Math.min(last, chosen ?? (interesting >= 0 ? interesting : last))
  return (
    <section>
      <h2>Follow one payment down the waterfall</h2>
      <p className="quiet">
        Each line takes money until its target is reached, and the rest falls to the next one. Change any number.
      </p>
      <Cascade
        report={report}
        text={text}
        chosen={payment}
        onChoose={setChosen}
        onChange={(line, part, value) => onChange(setTier(text, line, part, value))}
      />
    </section>
  )
}

function Exit({ report, other, money }: Compared & Money) {
  const [chosen, setChosen] = useState(20)
  const exit = report.exits[chosen]
  if (!exit) return null
  const value = (part: number) => `${Math.round(part * 100)}%`
  return (
    <section>
      <h2>What if the rest is sold for another price?</h2>
      <p className="answer" aria-live="polite">
        For {money(exit.price)}, {value(exit.part)} of its value, the manager ends with {money(exit.manager)} and
        investors earn {percent(exit.irr)} a year.
        {exit.clawback >= 1e7 && ` The manager gives back ${money(exit.clawback)}.`}
      </p>
      <input
        type="range"
        aria-label="Price for what is left, as a part of its value today"
        aria-valuetext={value(exit.part)}
        min={0}
        max={report.exits.length - 1}
        value={chosen}
        onChange={(event) => setChosen(Number(event.target.value))}
      />
      <Chart
        title={`Carried interest over the life of ${report.name}, for each price of what is left`}
        x={report.exits.map((exit) => exit.part)}
        showX={value}
        showY={millions}
        ticks={[0, 0.5, 1, 1.5, 2, 2.5].map((at) => ({ at, text: value(at) }))}
        at={chosen}
        level={{ name: 'Paid until today', at: report.manager.carry_paid }}
        series={[
          {
            name: `The manager keeps, waterfall for ${report.whole_fund ? 'the whole fund' : 'each deal'}`,
            values: report.exits.map((exit) => exit.manager),
            tone: 'manager',
            area: 'zero',
          },
          {
            name: `For ${other.whole_fund ? 'the whole fund' : 'each deal'}`,
            values: other.exits.map((exit) => exit.manager),
            tone: 'compared',
          },
        ]}
        height={260}
      />
    </section>
  )
}

function Balance({ report }: { report: Report }) {
  const received = report.history.map((moment) => moment.received)
  return (
    <Chart
      title={`What investors of ${report.name} paid, received and still have, in ${report.currency} million`}
      x={report.history.map((moment) => days(moment.date))}
      showX={showDay}
      showY={millions}
      ticks={years(report.first_closing, report.date)}
      series={[
        {
          name: 'Received and value',
          values: report.history.map((moment) => moment.received + moment.value),
          tone: 'value',
          area: received,
        },
        { name: 'Received', values: received, tone: 'investors', area: 'zero' },
        { name: 'Paid in', values: report.history.map((moment) => moment.paid_in), tone: 'ink' },
      ]}
      height={260}
    />
  )
}

function Remarks({ report }: { report: Report }) {
  const { without_credit_line: without, index, fee_payers } = report
  return (
    <>
      {report.investors.map(
        ({ name, own_terms: own }) =>
          own !== null && (
            <p key={name}>
              With the terms of the others, {name} would have {millions(Math.abs(own))} million {own < 0 ? 'more' : 'less'}.
            </p>
          ),
      )}
      {without && (
        <p>
          The credit line changes the yearly return from {percent(without.irr)} to {percent(fee_payers.irr)}.
        </p>
      )}
      {index && (
        <p>
          Compared with the index in the file, investors have {times(index.ks_pme)} the money, or{' '}
          {percent(index.direct_alpha)} more a year.
        </p>
      )}
    </>
  )
}

interface EditorProps {
  text: string
  error: string | null
  name: string
  onChange: (text: string) => void
  onOpen: (state: State) => void
}

function Editor({ text, error, name, onChange, onOpen }: EditorProps) {
  const field = useRef<HTMLTextAreaElement>(null)
  const file = useRef<HTMLInputElement>(null)
  const rows = text.split('\n')
  const wrong = Number(/line (\d+)/.exec(error ?? '')?.[1])
  return (
    <section className="editor">
      <h2>The whole fund is this text</h2>
      <p className="quiet">
        Everything above changes it, and you can write in it too. All sentences are in the{' '}
        <a href={`${REPOSITORY}/blob/main/docs/terms.md`}>description of the language</a>.
      </p>
      <div className="paper">
        <pre aria-hidden="true">
          {rows.map((_, i) => (
            <span key={i} className={wrong === i + 1 ? 'wrong' : undefined}>
              {i + 1}
              {'\n'}
            </span>
          ))}
        </pre>
        <textarea
          ref={field}
          aria-label="The fund as text"
          spellCheck={false}
          rows={rows.length}
          value={text}
          onChange={(event) => onChange(event.target.value)}
        />
      </div>
      {error && <p className="error">{error[0]?.toUpperCase() + error.slice(1)}.</p>}
      <div className="buttons">
        <button type="button" onClick={() => file.current?.click()}>
          Open a file
        </button>
        <input
          ref={file}
          type="file"
          hidden
          accept=".fund,.txt,text/plain"
          onChange={async (event) => {
            const text = await event.target.files?.[0]?.text()
            event.target.value = ''
            if (text === undefined) return
            try {
              onOpen(open(text))
            } catch {
              onChange(text) // The mistake is shown next to the text.
            }
          }}
        />
        <button type="button" onClick={() => save(`${name}.fund`, text, 'text/plain')}>
          Save the file
        </button>
      </div>
    </section>
  )
}

const root = document.getElementById('root')
if (root) {
  await start()
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
}

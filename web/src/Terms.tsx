import { useRef } from 'react'
import { Sentence } from './Sentence'
import { OPTIONAL, addTerm, lines, removeLine, replace, setLine } from './text'

/** The sentences about investors and terms. A checkbox takes a term out of the fund, or puts it in. */
export function Terms({ text, onChange }: { text: string; onChange: (text: string) => void }) {
  // The sentence of a term that was taken out, to put the same one back.
  const taken = useRef(new Map<string, string>())
  const terms = lines(text, 'terms')
  const optional = (line: string) => OPTIONAL.find((term) => line.trim().startsWith(term.starts))
  const row = (line: { number: number; text: string }) => (
    <Sentence
      line={line.text}
      onChange={(part, value) => onChange(setLine(text, line.number, replace(line.text, part, value)))}
    />
  )
  return (
    <div className="terms">
      <h3>Investors</h3>
      <ul>
        {lines(text, 'investors').map((line) => (
          <li key={line.number}>{row(line)}</li>
        ))}
      </ul>
      <h3>Terms</h3>
      <ul>
        {terms
          .filter((line) => !optional(line.text))
          .map((line) => (
            <li key={line.number}>{row(line)}</li>
          ))}
      </ul>
      <h3>Terms that a fund can do without</h3>
      <ul>
        {OPTIONAL.map((term) => {
          const line = terms.find((line) => optional(line.text) === term)
          const sentence = taken.current.get(term.starts) ?? term.sentence
          return (
            <li key={term.starts} className={line ? 'choice' : 'choice out'}>
              <input
                type="checkbox"
                aria-label={`The fund has this term: ${line?.text.trim() ?? sentence}`}
                checked={line !== undefined}
                onChange={() => {
                  if (line) taken.current.set(term.starts, line.text.trim())
                  onChange(line ? removeLine(text, line.number) : addTerm(text, sentence))
                }}
              />
              {line ? row(line) : <span className="sentence">{sentence}</span>}
            </li>
          )
        })}
      </ul>
    </div>
  )
}

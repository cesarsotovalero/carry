import { quoted } from './text'

/** Each sentence that was read from a contract, next to the words that it comes from. */
export function Contract({ text, file }: { text: string; file: string | null }) {
  const read = quoted(text)
  if (read.length === 0) return null
  return (
    <section id="contract">
      <h2>What the contract says</h2>
      <p className="quiet">
        A language model found these terms in {file ? <a href={file}>the contract of the fund</a> : 'the contract of the fund'}. A term
        counts only if its words are in the contract, and you can check each one.
      </p>
      <ul className="contract">
        {read.map(({ sentence, only, quotes }) => (
          <li key={only + sentence}>
            <p className="sentence">
              {sentence}
              {only && !sentence.startsWith('waterfall') && <small> for {only}</small>}
            </p>
            <div>
              {quotes.map(({ words, place }) => {
                const page = /page (\d+)$/.exec(place)?.[1]
                return (
                  <blockquote key={words}>
                    {words} {file && page ? <a href={`${file}#page=${page}`}>{place}</a> : <span>{place}</span>}
                  </blockquote>
                )
              })}
            </div>
          </li>
        ))}
      </ul>
    </section>
  )
}

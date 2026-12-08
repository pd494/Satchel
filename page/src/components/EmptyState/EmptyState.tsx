export function EmptyState({ query, hasItems }: { query: string; hasItems: boolean }) {
  let head = "Nothing saved yet"
  let rest = "Text Satchel a link, photo, or note, and it shows up here."
  if (query) {
    head = "No matches"
    rest = `Nothing matches "${query}". Text Satchel to search deeper.`
  } else if (hasItems) {
    head = "Nothing here"
    rest = "No saves match these filters."
  }
  return (
    <p className="px-[30px] py-[60px] text-center text-[14px] text-gray">
      <b className="mb-[5px] block font-gs text-[17px] font-semibold text-ink">{head}</b>
      {rest}
    </p>
  )
}

import { Search, X } from "lucide-react"

import { Screen } from "@/model/screen"

export function SearchField({
  value,
  desktop,
  onChange,
}: {
  value: string
  desktop: boolean
  onChange: (value: string) => void
}) {
  return (
    <label className="flex h-[38px] min-w-0 flex-1 items-center gap-[7px] rounded-xl bg-[rgba(118,118,128,.12)] px-2.5 text-gray transition-[box-shadow,background] duration-150 focus-within:bg-white focus-within:shadow-[0_0_0_3.5px_rgba(11,132,254,.35),inset_0_0_0_1px_rgba(11,132,254,.6)] desk:h-8 desk:max-w-[360px] desk:rounded-lg">
      <Search size={15} className="flex-none" aria-hidden />
      <input
        ref={Screen.focusOnShortcut}
        className="min-w-0 flex-1 bg-transparent text-[16px] text-ink outline-0 placeholder:text-gray desk:text-[13.5px] [&::-webkit-search-cancel-button]:hidden"
        type="search"
        enterKeyHint="search"
        autoComplete="off"
        spellCheck={false}
        placeholder="Search your satchel"
        aria-label="Search your satchel"
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
      {value ? (
        <button className="grid size-[18px] place-items-center rounded-full bg-[#aeaeb2] text-white" aria-label="Clear" onClick={() => onChange("")}>
          <X size={11} strokeWidth={3} aria-hidden />
        </button>
      ) : desktop ? (
        <kbd className="rounded-[4px] px-[5px] text-[11px] shadow-[inset_0_0_0_.5px_rgba(0,0,0,.2)]">{Screen.SHORTCUT_HINT}</kbd>
      ) : null}
    </label>
  )
}

import { CheckIcon, ChevronIcon, KindIcon } from "@/components/icons"
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import {
  defaultCustomRange,
  filterLabel,
  hasFilters,
  NO_FILTERS,
  savedInRange,
  SINCE_OPTIONS,
  type DateRange,
  type Filters,
  type SinceKey,
} from "@/filters"
import { formatCount, localDay } from "@/lib/format"
import { KINDS } from "@/kinds"
import { cn } from "@/lib/utils"
import type { Item, Kind } from "@/types"

const HEADING_CLASS =
  "flex justify-between px-[14px] pt-2.5 pb-[5px] text-[12px] font-semibold tracking-[.03em] text-gray uppercase desk:px-[9px] desk:pt-[7px] desk:pb-1 desk:text-[11px] desk:tracking-normal desk:text-[#8e8e93] desk:normal-case"

const DATE_LABEL_CLASS =
  "flex min-w-0 flex-1 flex-col gap-[3px] text-[11px] font-semibold text-gray desk:gap-0.5 desk:text-[10.5px] desk:text-[#8e8e93]"

const DATE_INPUT_CLASS =
  "h-[34px] w-full min-w-0 rounded-[9px] border-0 bg-white px-2 text-[14px] font-medium text-blue shadow-[0_0_0_.5px_rgba(0,0,0,.12)] desk:h-[26px] desk:rounded-md desk:px-1.5 desk:text-[12px] desk:font-normal desk:text-ink desk:shadow-[0_0_0_.5px_rgba(0,0,0,.15)]"

const ROW_DIVIDER_CLASS =
  "before:absolute before:top-0 before:right-0 before:left-[14px] before:h-[.5px] before:bg-[rgba(60,60,67,.2)] before:content-[''] desk:before:hidden"

const ROW_GAP_CLASS =
  "mt-[7px] after:absolute after:inset-x-0 after:-top-[7px] after:h-[7px] after:bg-black/5 after:content-[''] desk:mt-1 desk:after:inset-x-[9px] desk:after:-top-[3px] desk:after:h-[.5px] desk:after:bg-black/12"

const ROW_ICON_CLASS =
  "flex-none text-[#3a3a3c] desk:text-[#6e6e73] desk:group-data-[highlighted]:text-white"

export function FilterMenu({
  items,
  filters,
  onFiltersChange,
}: {
  items: Item[]
  filters: Filters
  onFiltersChange: (filters: Filters, motion: "still" | "fade") => void
}) {
  const today = localDay(new Date())
  const active = hasFilters(filters)

  function countFor(kind: Kind | "all") {
    let count = 0
    for (const item of items) {
      if (savedInRange(item, filters) && (kind === "all" || item.kind === kind)) count++
    }
    return count
  }

  function chooseSince(value: string) {
    if (!value) return
    const since = value as SinceKey
    const needsRange = since === "custom" && !filters.range.from && !filters.range.to
    onFiltersChange(
      { ...filters, since, range: needsRange ? defaultCustomRange() : filters.range },
      "still",
    )
  }

  function chooseRange(edge: keyof DateRange, value: string) {
    onFiltersChange({ ...filters, range: { ...filters.range, [edge]: value } }, "still")
  }

  function toggleKind(kind: Kind) {
    const kinds = filters.kinds.includes(kind)
      ? filters.kinds.filter((picked) => picked !== kind)
      : [...filters.kinds, kind]
    onFiltersChange({ ...filters, kinds }, "still")
  }

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          className={cn(
            "group/kind flex h-[38px] items-center gap-[5px] rounded-xl py-0 pr-[11px] pl-3 text-[14px] font-semibold whitespace-nowrap transition-[background,color,scale] duration-200 active:scale-[.97]",
            "desk:h-8 desk:gap-1.5 desk:rounded-lg desk:pr-2.5 desk:pl-[11px] desk:text-[13px] desk:active:scale-100",
            active
              ? "bg-blue/12 text-blue"
              : "bg-[rgba(118,118,128,.12)] desk:bg-[rgba(118,118,128,.1)] desk:hover:bg-[rgba(118,118,128,.16)]",
          )}
        >
          <span>{filterLabel(filters)}</span>
          <ChevronIcon className="transition-transform duration-[250ms] ease-spring group-data-[state=open]/kind:rotate-180" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        <div className={HEADING_CLASS}>Saved</div>
        <div onKeyDown={(event) => event.stopPropagation()}>
          <ToggleGroup type="single" value={filters.since} onValueChange={chooseSince}>
            {SINCE_OPTIONS.map((option) => (
              <ToggleGroupItem key={option.key} value={option.key}>
                {option.short}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
          {filters.since === "custom" && (
            <div className="mx-2.5 mb-2 flex gap-2 desk:mx-1 desk:mb-1.5 desk:gap-1.5">
              <label className={DATE_LABEL_CLASS}>
                From
                <input
                  className={DATE_INPUT_CLASS}
                  type="date"
                  value={filters.range.from}
                  max={filters.range.to || today}
                  onChange={(event) => chooseRange("from", event.target.value)}
                />
              </label>
              <label className={DATE_LABEL_CLASS}>
                To
                <input
                  className={DATE_INPUT_CLASS}
                  type="date"
                  value={filters.range.to}
                  min={filters.range.from}
                  max={today}
                  onChange={(event) => chooseRange("to", event.target.value)}
                />
              </label>
            </div>
          )}
        </div>
        <div className={HEADING_CLASS}>
          Kind <i className="font-medium tracking-normal normal-case not-italic">pick any</i>
        </div>
        {[{ kind: "all" as const, name: "All kinds" }, ...KINDS].map((row, index) => (
          <DropdownMenuCheckboxItem
            key={row.kind}
            className={cn(index > 0 && ROW_DIVIDER_CLASS, index === 1 && ROW_GAP_CLASS)}
            checked={row.kind === "all" ? filters.kinds.length === 0 : filters.kinds.includes(row.kind)}
            indicator={<CheckIcon />}
            onSelect={(event) => event.preventDefault()}
            onCheckedChange={() => {
              if (row.kind === "all") onFiltersChange({ ...filters, kinds: [] }, "still")
              else toggleKind(row.kind)
            }}
          >
            <span className="flex-1 group-data-[state=checked]:font-semibold">{row.name}</span>
            <small className="text-[13px] text-gray desk:text-[12px] desk:text-[#a1a1a6] desk:tabular-nums desk:group-data-[highlighted]:text-white">
              {formatCount(countFor(row.kind))}
            </small>
            <KindIcon name={row.kind} className={ROW_ICON_CLASS} />
          </DropdownMenuCheckboxItem>
        ))}
        {active && (
          <DropdownMenuItem
            className="mt-[7px] flex h-[42px] items-center justify-center border-t-[7px] border-black/5 text-center text-[15px] font-semibold text-blue desk:mt-[5px] desk:h-7 desk:border-t-[.5px] desk:border-black/12 desk:pt-[3px] desk:pl-[31px] desk:justify-start desk:text-[13px]"
            onSelect={(event) => {
              event.preventDefault()
              onFiltersChange(NO_FILTERS, "fade")
            }}
          >
            Clear filters
          </DropdownMenuItem>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

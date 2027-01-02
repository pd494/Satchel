import { clsx } from "clsx"
import { Check, ChevronDown } from "lucide-react"
import { DropdownMenu, ToggleGroup } from "radix-ui"
import { useMemo } from "react"

import { KindIcon } from "@/components/KindIcon/KindIcon"
import { Filters } from "@/model/filters"
import { Saved, type Kind } from "@/model/saved"

const HEADING_CLASS = "px-2.5 pt-2 pb-1 text-[11px] font-semibold text-gray"
const DATE_CLASS = "h-7 w-full rounded-md bg-white px-1.5 text-[12px] shadow-[0_0_0_.5px_rgba(0,0,0,.15)]"
const ROWS: readonly (Kind | "all")[] = ["all", ...Saved.KINDS]

export function FilterMenu({
  items,
  filters,
  onChange,
}: {
  items: readonly Saved[]
  filters: Filters
  onChange: (filters: Filters) => void
}) {
  const counts = useMemo(() => {
    const counts = new Map<Kind | "all", number>()
    for (const item of items) {
      if (!filters.savedInRange(item)) continue
      counts.set(item.kind, (counts.get(item.kind) ?? 0) + 1)
      counts.set("all", (counts.get("all") ?? 0) + 1)
    }
    return counts
  }, [items, filters])
  const today = Filters.day(new Date())

  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger
        className={clsx(
          "group flex h-[38px] items-center justify-center gap-1.5 rounded-xl px-3 text-[14px] font-semibold whitespace-nowrap desk:h-8 desk:rounded-lg desk:text-[13px]",
          filters.active ? "bg-blue/12 text-blue" : "bg-[rgba(118,118,128,.12)]",
        )}
      >
        {filters.label}
        <ChevronDown size={14} className="transition-transform duration-200 group-data-[state=open]:rotate-180" aria-hidden />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="end"
          sideOffset={8}
          className="z-30 max-h-[min(520px,calc(100vh-120px))] w-[268px] origin-top-right overflow-y-auto rounded-xl bg-[rgba(246,246,248,.92)] p-[5px] shadow-[0_12px_40px_rgba(0,0,0,.18),0_0_0_.5px_rgba(0,0,0,.1)] backdrop-blur-[20px] data-[state=closed]:animate-pop-out data-[state=open]:animate-pop-in"
        >
          <p className={HEADING_CLASS}>Saved</p>
          <ToggleGroup.Root
            type="single"
            value={filters.since}
            onValueChange={(since) => {
              if (Filters.isSince(since)) onChange(filters.savedSince(since))
            }}
            className="mx-1 mb-1.5 flex rounded-[7px] bg-[rgba(118,118,128,.12)] p-0.5"
          >
            {Object.entries(Filters.SINCE).map(([since, option]) => (
              <ToggleGroup.Item
                key={since}
                value={since}
                className="h-6 flex-1 rounded-[5px] text-[11.5px] font-medium data-[state=on]:bg-white data-[state=on]:font-semibold data-[state=on]:shadow-[0_1px_2px_rgba(0,0,0,.14)]"
              >
                {option.short}
              </ToggleGroup.Item>
            ))}
          </ToggleGroup.Root>
          {filters.since === "custom" ? (
            <div className="mx-1 mb-1.5 flex gap-1.5 text-[10.5px] text-gray">
              <label className="flex-1">
                From
                <input
                  className={DATE_CLASS}
                  type="date"
                  value={filters.from}
                  max={filters.to || today}
                  onChange={(event) => onChange(filters.savedBetween(event.target.value, filters.to))}
                />
              </label>
              <label className="flex-1">
                To
                <input
                  className={DATE_CLASS}
                  type="date"
                  value={filters.to}
                  min={filters.from}
                  max={today}
                  onChange={(event) => onChange(filters.savedBetween(filters.from, event.target.value))}
                />
              </label>
            </div>
          ) : null}
          <p className={HEADING_CLASS}>Kind</p>
          {ROWS.map((kind) => (
            <DropdownMenu.CheckboxItem
              key={kind}
              checked={kind === "all" ? filters.kinds.size === 0 : filters.kinds.has(kind)}
              onSelect={(event) => event.preventDefault()}
              onCheckedChange={() => onChange(filters.toggled(kind))}
              className="group flex h-7 cursor-default items-center gap-[9px] rounded-[6px] px-[9px] text-[13px] outline-none data-[highlighted]:bg-blue data-[highlighted]:text-white"
            >
              <span className="w-[13px] text-blue group-data-[highlighted]:text-white">
                <DropdownMenu.ItemIndicator>
                  <Check size={13} strokeWidth={3} aria-hidden />
                </DropdownMenu.ItemIndicator>
              </span>
              <span className="flex-1 group-data-[state=checked]:font-semibold">
                {kind === "all" ? "All kinds" : Saved.KIND_NAMES[kind]}
              </span>
              <small className="text-[12px] text-gray tabular-nums group-data-[highlighted]:text-white">
                {(counts.get(kind) ?? 0).toLocaleString("en-US")}
              </small>
              <KindIcon kind={kind} size={14} />
            </DropdownMenu.CheckboxItem>
          ))}
          {filters.active ? (
            <DropdownMenu.Item
              onSelect={() => onChange(Filters.NONE)}
              className="mt-1 h-7 rounded-[6px] px-[9px] pl-[31px] text-[13px] leading-7 text-blue outline-none data-[highlighted]:bg-blue data-[highlighted]:text-white"
            >
              Clear filters
            </DropdownMenu.Item>
          ) : null}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  )
}

import { daysAgoAsDay, daysSinceSaved, localDay, shortDay } from "@/lib/format"
import { kindName } from "@/kinds"
import type { Item, Kind } from "@/types"

export type SinceKey = "any" | "today" | "week" | "month" | "custom"

export type DateRange = { from: string; to: string }

export type Filters = {
  kinds: Kind[]
  since: SinceKey
  range: DateRange
}

export const NO_FILTERS: Filters = { kinds: [], since: "any", range: { from: "", to: "" } }

export const SINCE_OPTIONS: {
  key: SinceKey
  short: string
  long: string
  maxDaysOld: number | null
}[] = [
  { key: "any", short: "Any", long: "Any time", maxDaysOld: Infinity },
  { key: "today", short: "Today", long: "Today", maxDaysOld: 0 },
  { key: "week", short: "Week", long: "This week", maxDaysOld: 6 },
  { key: "month", short: "Month", long: "This month", maxDaysOld: 31 },
  { key: "custom", short: "Custom", long: "Custom", maxDaysOld: null },
]

export function defaultCustomRange(): DateRange {
  return { from: daysAgoAsDay(14), to: localDay(new Date()) }
}

function sinceOption(since: SinceKey) {
  return SINCE_OPTIONS.find((option) => option.key === since) ?? SINCE_OPTIONS[0]!
}

export function savedInRange(item: Item, filters: Filters) {
  if (filters.since === "any") return true
  if (filters.since !== "custom") {
    const maxDaysOld = sinceOption(filters.since).maxDaysOld ?? Infinity
    return daysSinceSaved(item) <= maxDaysOld
  }
  const day = localDay(new Date(item.savedAt))
  const { from, to } = filters.range
  return (!from || day >= from) && (!to || day <= to)
}

export function matchesKinds(item: Item, filters: Filters) {
  return filters.kinds.length === 0 || filters.kinds.includes(item.kind)
}

export function matchesQuery(item: Item, query: string) {
  if (!query) return true
  const searchable = [
    item.title,
    item.text,
    item.domain,
    item.subtitle,
    item.why,
    kindName(item.kind),
    ...(item.tags ?? []),
  ]
  return searchable.join(" ").toLowerCase().includes(query)
}

export function hasFilters(filters: Filters) {
  return filters.kinds.length > 0 || filters.since !== "any"
}

function sinceLabel(filters: Filters) {
  if (filters.since !== "custom") return sinceOption(filters.since).long
  const { from, to } = filters.range
  if (from && to) return `${shortDay(from)} – ${shortDay(to)}`
  if (from) return `Since ${shortDay(from)}`
  if (to) return `Until ${shortDay(to)}`
  return "Any time"
}

export function filterLabel(filters: Filters) {
  const [firstKind] = filters.kinds
  if (firstKind === undefined) return filters.since === "any" ? "All" : sinceLabel(filters)
  if (filters.since !== "any") return `Filters · ${filters.kinds.length + 1}`
  if (filters.kinds.length === 1) return kindName(firstKind)
  return `${kindName(firstKind)} +${filters.kinds.length - 1}`
}

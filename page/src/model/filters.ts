import { Saved, type Kind } from "@/model/saved"

export type Since = "any" | "today" | "week" | "month" | "custom"

export class Filters {
  static readonly SINCE: Record<Since, { short: string; long: string; maxDaysOld: number }> = {
    any: { short: "Any", long: "Any time", maxDaysOld: Infinity },
    today: { short: "Today", long: "Today", maxDaysOld: 0 },
    week: { short: "Week", long: "This week", maxDaysOld: 6 },
    month: { short: "Month", long: "This month", maxDaysOld: 31 },
    custom: { short: "Custom", long: "Custom", maxDaysOld: Infinity },
  }

  static readonly NONE = new Filters(new Set(), "any", "", "")

  constructor(
    readonly kinds: ReadonlySet<Kind>,
    readonly since: Since,
    readonly from: string,
    readonly to: string,
  ) {}

  static isSince(value: string): value is Since {
    return value in Filters.SINCE
  }

  static day(date: Date) {
    return date.toLocaleDateString("en-CA")
  }

  get active() {
    return this.kinds.size > 0 || this.since !== "any"
  }

  get label() {
    const [first] = this.kinds
    if (first !== undefined && this.since !== "any") return `Filters · ${this.kinds.size + 1}`
    if (first !== undefined) {
      const name = Saved.KIND_NAMES[first]
      return this.kinds.size === 1 ? name : `${name} +${this.kinds.size - 1}`
    }
    if (this.since !== "custom") return this.since === "any" ? "All" : Filters.SINCE[this.since].long
    if (this.from && this.to) return `${Filters.shortDay(this.from)} – ${Filters.shortDay(this.to)}`
    if (this.from) return `Since ${Filters.shortDay(this.from)}`
    if (this.to) return `Until ${Filters.shortDay(this.to)}`
    return "Any time"
  }

  savedInRange(item: Saved) {
    if (this.since !== "custom") return item.daysOld <= Filters.SINCE[this.since].maxDaysOld
    const day = Filters.day(item.savedAt)
    return (!this.from || day >= this.from) && (!this.to || day <= this.to)
  }

  admits(item: Saved, query: string) {
    const kindMatches = this.kinds.size === 0 || this.kinds.has(item.kind)
    return kindMatches && this.savedInRange(item) && item.matches(query)
  }

  toggled(kind: Kind | "all") {
    const kinds = new Set(this.kinds)
    if (kind === "all") kinds.clear()
    else if (!kinds.delete(kind)) kinds.add(kind)
    return new Filters(kinds, this.since, this.from, this.to)
  }

  savedSince(since: Since) {
    if (since !== "custom" || this.from || this.to) return new Filters(this.kinds, since, this.from, this.to)
    const twoWeeksAgo = new Date(Date.now() - 14 * 86_400_000)
    return new Filters(this.kinds, since, Filters.day(twoWeeksAgo), Filters.day(new Date()))
  }

  savedBetween(from: string, to: string) {
    return new Filters(this.kinds, this.since, from, to)
  }

  private static shortDay(day: string) {
    return new Date(`${day}T12:00`).toLocaleDateString("en-US", { month: "short", day: "numeric" })
  }
}

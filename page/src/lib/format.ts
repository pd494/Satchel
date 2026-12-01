import type { Item } from "@/types"

const MS_PER_DAY = 864e5

export function formatCount(count: number) {
  return count.toLocaleString("en-US")
}

function startOfDay(date: Date) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate())
}

export function localDay(date: Date) {
  return date.toLocaleDateString("en-CA")
}

export function shortDay(day: string) {
  return new Date(`${day}T12:00`).toLocaleDateString("en-US", { month: "short", day: "numeric" })
}

export function daysSinceSaved(item: Item) {
  const today = startOfDay(new Date()).getTime()
  const savedDay = startOfDay(new Date(item.savedAt)).getTime()
  return Math.round((today - savedDay) / MS_PER_DAY)
}

export function daysAgoAsDay(days: number) {
  return localDay(new Date(Date.now() - days * MS_PER_DAY))
}

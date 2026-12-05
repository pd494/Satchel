import type { Item } from "@/types"

const MS_PER_DAY = 864e5

export function formatCount(count: number) {
  return count.toLocaleString("en-US")
}

export function clampAspectRatio(aspectRatio = 1) {
  return Math.min(1.91, Math.max(0.8, aspectRatio))
}

export function webUrl(url = "") {
  try {
    const parsed = new URL(url)
    return parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.href : ""
  } catch {
    return ""
  }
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

export function savedLabel(item: Item) {
  const saved = new Date(item.savedAt)
  const minutes = Math.round((Date.now() - saved.getTime()) / 60000)
  const days = daysSinceSaved(item)
  if (minutes < 1) return "just now"
  if (minutes < 60) return `${minutes}m ago`
  if (days === 0) return `${Math.floor(minutes / 60)}h ago`
  if (days === 1) return "Yesterday"
  if (days < 7) return saved.toLocaleDateString("en-US", { weekday: "short" })
  const sameYear = saved.getFullYear() === new Date().getFullYear()
  return saved.toLocaleDateString(
    "en-US",
    sameYear ? { month: "short", day: "numeric" } : { month: "short", day: "numeric", year: "numeric" },
  )
}

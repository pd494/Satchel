import type { Item, LiveMessage, PageInfo, SavedRow } from "@/types"

const JSON_HEADERS = { "content-type": "application/json" }

export type PageResult =
  | { status: "found"; page: PageInfo }
  | { status: "missing" }
  | { status: "failed" }

export async function signIn(token: string): Promise<boolean> {
  try {
    const response = await fetch("/api/sign-in", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ token }),
    })
    return response.ok
  } catch {
    return false
  }
}

export async function loadPage(): Promise<PageResult> {
  try {
    const response = await fetch("/api/page", {
      headers: { accept: "application/json" },
      cache: "no-store",
    })
    if (response.status === 404) return { status: "missing" }
    if (!response.ok) return { status: "failed" }
    const body = await response.json()
    return {
      status: "found",
      page: { public: body.public === true, signed_in: body.signed_in === true },
    }
  } catch {
    return { status: "failed" }
  }
}

export type VisibilityResult =
  | { status: "changed"; isPublic: boolean }
  | { status: "signed-out" }
  | { status: "failed" }

export async function saveVisibility(isPublic: boolean): Promise<VisibilityResult> {
  try {
    const response = await fetch("/api/visibility", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ public: isPublic }),
    })
    if (response.status === 401) return { status: "signed-out" }
    if (!response.ok) return { status: "failed" }
    const body = await response.json()
    return { status: "changed", isPublic: body.public === true }
  } catch {
    return { status: "failed" }
  }
}

export function openLive() {
  const scheme = location.protocol === "https:" ? "wss" : "ws"
  return new WebSocket(`${scheme}://${location.host}/api/items`)
}

export function applyLiveMessage(current: Item[], message: LiveMessage): Item[] {
  if ("items" in message) return message.items.map(toItem)
  if ("removed" in message) return current.filter((item) => item.id !== String(message.removed))
  const changed = toItem(message.item)
  const index = current.findIndex((item) => item.id === changed.id)
  if (index === -1) return [changed, ...current]
  const next = [...current]
  next[index] = changed
  return next
}

function hostname(url: string) {
  try {
    return new URL(url).hostname.replace(/^www\./, "")
  } catch {
    return url
  }
}

function fileName(url: string) {
  const last = url.split("/").pop() ?? url
  try {
    return decodeURIComponent(last)
  } catch {
    return last
  }
}

function initials(name: string) {
  const letters = name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0]!.toUpperCase())
  return letters.join("") || "?"
}

function toItem(row: SavedRow): Item {
  const item: Item = {
    id: String(row.id),
    kind: row.media,
    savedAt: new Date(row.created_at * 1000).toISOString(),
    why: row.context ?? undefined,
    imageUrl: row.image_ratio === null ? undefined : `/api/images/${row.id}`,
    aspectRatio: row.image_ratio ?? undefined,
    searchText: row.description ?? undefined,
  }
  if (row.due_at !== null) {
    const when = new Date(row.due_at * 1000).toLocaleString("en-US", {
      weekday: "short",
      month: "short",
      day: "numeric",
      hour: "numeric",
      minute: "2-digit",
    })
    return { ...item, kind: "reminder", title: row.content, when }
  }
  switch (row.media) {
    case "link":
      return { ...item, title: row.title ?? undefined, domain: hostname(row.content), url: row.content }
    case "note":
      return { ...item, text: row.content }
    case "voice":
      return { ...item, text: row.title ?? undefined }
    case "contact": {
      const name = row.title ?? "Contact"
      return { ...item, title: name, initials: initials(name) }
    }
    case "location":
      return { ...item, title: row.title ?? "Shared location" }
    case "file":
      return { ...item, title: fileName(row.content) }
    default:
      return item
  }
}

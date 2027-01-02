import * as v from "valibot"

const MEDIA = ["link", "image", "video", "note", "voice", "location", "contact", "file"] as const

export type Kind = (typeof MEDIA)[number] | "reminder"

type SavedRow = v.InferOutput<typeof Saved.ROW>

export class Saved {
  static readonly ROW = v.object({
    id: v.number(),
    media: v.picklist(MEDIA),
    content: v.string(),
    title: v.nullable(v.string()),
    context: v.nullable(v.string()),
    description: v.nullable(v.string()),
    created_at: v.number(),
    due_at: v.nullable(v.number()),
    image_ratio: v.nullable(v.number()),
  })

  static readonly KIND_NAMES: Record<Kind, string> = {
    link: "Links",
    image: "Photos",
    video: "Videos",
    note: "Notes",
    voice: "Voice memos",
    location: "Places",
    contact: "Contacts",
    file: "Files",
    reminder: "Reminders",
  }

  static readonly KINDS: readonly Kind[] = [...MEDIA, "reminder"]

  readonly kind: Kind
  readonly savedAt: Date

  constructor(
    private readonly row: SavedRow,
    readonly fresh: boolean,
  ) {
    this.kind = row.due_at === null ? row.media : "reminder"
    this.savedAt = new Date(row.created_at * 1000)
  }

  get id() {
    return this.row.id
  }

  get title(): string | null {
    switch (this.kind) {
      case "reminder":
        return this.row.content
      case "link":
        return this.row.title ?? this.domain
      case "file": {
        const name = this.row.content.split("/").pop() ?? this.row.content
        try {
          return decodeURIComponent(name)
        } catch {
          return name
        }
      }
      case "contact":
        return this.row.title ?? "Contact"
      case "location":
        return this.row.title ?? "Shared location"
      case "note":
      case "voice":
        return null
      case "image":
      case "video":
        return this.row.title
    }
  }

  get text() {
    if (this.kind === "note") return this.row.content
    if (this.kind === "voice") return this.row.title
    return null
  }

  get kindName() {
    return Saved.KIND_NAMES[this.kind].replace(/s$/, "")
  }

  get domain() {
    if (this.kind !== "link") return null
    return URL.parse(this.row.content)?.hostname.replace(/^www\./, "") ?? this.row.content
  }

  get source() {
    return this.domain === this.title ? null : this.domain
  }

  get url() {
    const url = this.kind === "link" ? URL.parse(this.row.content) : null
    return url?.protocol === "https:" || url?.protocol === "http:" ? url.href : null
  }

  get imageUrl() {
    return this.row.image_ratio === null ? null : `/api/images/${this.row.id}`
  }

  get aspectRatio() {
    return Math.min(1.91, Math.max(0.8, this.row.image_ratio ?? 1))
  }

  get why() {
    return this.row.context
  }

  get when() {
    if (this.row.due_at === null) return null
    return new Date(this.row.due_at * 1000).toLocaleString("en-US", {
      weekday: "short",
      month: "short",
      day: "numeric",
      hour: "numeric",
      minute: "2-digit",
    })
  }

  get daysOld() {
    const today = new Date().setHours(0, 0, 0, 0)
    const savedDay = new Date(this.savedAt).setHours(0, 0, 0, 0)
    return Math.round((today - savedDay) / 86_400_000)
  }

  get savedLabel() {
    const minutes = Math.round((Date.now() - this.savedAt.getTime()) / 60_000)
    const days = this.daysOld
    if (minutes < 1) return "just now"
    if (minutes < 60) return `${minutes}m ago`
    if (days === 0) return `${Math.floor(minutes / 60)}h ago`
    if (days === 1) return "yesterday"
    if (days < 7) return this.savedAt.toLocaleDateString("en-US", { weekday: "short" })
    const sameYear = this.savedAt.getFullYear() === new Date().getFullYear()
    return this.savedAt.toLocaleDateString(
      "en-US",
      sameYear ? { month: "short", day: "numeric" } : { month: "short", day: "numeric", year: "numeric" },
    )
  }

  matches(query: string) {
    if (!query) return true
    const words = [this.title, this.text, this.domain, this.why, this.row.description, Saved.KIND_NAMES[this.kind]]
    return words.join(" ").toLowerCase().includes(query)
  }
}

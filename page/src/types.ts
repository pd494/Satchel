export type Kind =
  | "link"
  | "image"
  | "video"
  | "note"
  | "voice"
  | "location"
  | "contact"
  | "file"
  | "reminder"

export type Item = {
  id: string
  kind: Kind
  savedAt: string
  title?: string
  text?: string
  domain?: string
  why?: string
  aspectRatio?: number
  imageUrl?: string
  when?: string
  initials?: string
  url?: string
  searchText?: string
}

export type SavedRow = {
  id: number
  media: Exclude<Kind, "reminder">
  content: string
  title: string | null
  context: string | null
  description: string | null
  created_at: number
  due_at: number | null
  image_ratio: number | null
}

export type LiveMessage = { items: SavedRow[] } | { item: SavedRow } | { removed: number }

export type PageInfo = {
  public: boolean
  signed_in: boolean
}

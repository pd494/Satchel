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
  subtitle?: string
  why?: string
  tags?: string[]
}

export type PageInfo = {
  public: boolean
  signed_in: boolean
}

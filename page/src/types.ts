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

export type PageInfo = {
  public: boolean
  signed_in: boolean
}

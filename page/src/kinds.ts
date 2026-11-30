import type { Kind } from "@/types"

export const KINDS: { kind: Kind; name: string }[] = [
  { kind: "link", name: "Links" },
  { kind: "image", name: "Photos" },
  { kind: "video", name: "Videos" },
  { kind: "note", name: "Notes" },
  { kind: "voice", name: "Voice memos" },
  { kind: "location", name: "Places" },
  { kind: "contact", name: "Contacts" },
  { kind: "file", name: "Files" },
  { kind: "reminder", name: "Reminders" },
]

export function kindName(kind: Kind) {
  const found = KINDS.find((entry) => entry.kind === kind)
  return found ? found.name : kind
}

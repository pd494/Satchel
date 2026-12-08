import {
  AudioLines,
  Bell,
  File,
  Image,
  LayoutGrid,
  Link,
  MapPin,
  MessageCircle,
  User,
  Video,
  type LucideIcon,
} from "lucide-react"

import type { Kind } from "@/model/saved"

const ICONS: Record<Kind | "all", LucideIcon> = {
  all: LayoutGrid,
  link: Link,
  image: Image,
  video: Video,
  note: MessageCircle,
  voice: AudioLines,
  location: MapPin,
  contact: User,
  file: File,
  reminder: Bell,
}

export function KindIcon({ kind, size = 16 }: { kind: Kind | "all"; size?: number }) {
  const Icon = ICONS[kind]
  return <Icon size={size} strokeWidth={1.75} className="flex-none" aria-hidden />
}

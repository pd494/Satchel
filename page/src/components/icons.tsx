import type { ReactNode } from "react"

import type { Kind } from "@/types"

const KIND_PATHS: Record<Kind | "all", ReactNode> = {
  all: (
    <>
      <rect x="2" y="2" width="5" height="5" rx="1.5" />
      <rect x="9" y="2" width="5" height="5" rx="1.5" />
      <rect x="2" y="9" width="5" height="5" rx="1.5" />
      <rect x="9" y="9" width="5" height="5" rx="1.5" />
    </>
  ),
  link: <path d="M6.8 9.2a3 3 0 0 0 4.2 0l2.2-2.2A3 3 0 0 0 9 2.8l-.8.8M9.2 6.8a3 3 0 0 0-4.2 0L2.8 9A3 3 0 0 0 7 13.2l.8-.8" />,
  image: (
    <>
      <rect x="1.8" y="2.8" width="12.4" height="10.4" rx="2.2" />
      <circle cx="5.6" cy="6.3" r="1.2" />
      <path d="M2 11.2l3.4-3 2.8 2.4 2.2-1.8 3.6 3" />
    </>
  ),
  video: (
    <>
      <rect x="1.8" y="3.5" width="9" height="9" rx="2" />
      <path d="M10.8 7l3.4-2v6l-3.4-2z" />
    </>
  ),
  note: <path d="M2 7.5C2 4.5 4.7 2.5 8 2.5s6 2 6 5-2.7 5-6 5c-.9 0-1.8-.1-2.6-.4L2.6 13.4l.8-2.6C2.5 9.9 2 8.8 2 7.5z" />,
  voice: <path d="M2.5 7v2M5 5v6M7.5 3v10M10 5.5v5M12.5 6.5v3" />,
  location: (
    <>
      <path d="M8 14.2s4.8-4.2 4.8-8A4.8 4.8 0 0 0 3.2 6.2c0 3.8 4.8 8 4.8 8z" />
      <circle cx="8" cy="6.2" r="1.7" />
    </>
  ),
  contact: (
    <>
      <circle cx="8" cy="5.5" r="2.7" />
      <path d="M2.8 14c.5-2.7 2.7-4.2 5.2-4.2s4.7 1.5 5.2 4.2" />
    </>
  ),
  file: (
    <>
      <path d="M4 1.8h5l3.2 3.2v9.2H4z" />
      <path d="M9 1.8V5h3.2" />
    </>
  ),
  reminder: <path d="M8 1.8A4.3 4.3 0 0 0 3.7 6.1V9L2.3 11.4h11.4L12.3 9V6.1A4.3 4.3 0 0 0 8 1.8zM6.4 13.3a1.7 1.7 0 0 0 3.2 0" />,
}

export function KindIcon({
  name,
  size = 16,
  className,
}: {
  name: Kind | "all"
  size?: number
  className?: string
}) {
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {KIND_PATHS[name]}
    </svg>
  )
}

export function LockIcon({ width = 11, height = 13 }: { width?: number; height?: number }) {
  return (
    <svg width={width} height={height} viewBox="0 0 11 13" fill="currentColor" aria-hidden="true">
      <rect x="0.5" y="5.5" width="10" height="7" rx="2" />
      <path d="M2.8 5.5V3.8a2.7 2.7 0 0 1 5.4 0v1.7" fill="none" stroke="currentColor" strokeWidth="1.4" />
    </svg>
  )
}

export function GlobeIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
      <circle cx="8" cy="8" r="6.3" />
      <path d="M1.8 8h12.4M8 1.7c-2.2 2.4-2.2 10.2 0 12.6M8 1.7c2.2 2.4 2.2 10.2 0 12.6" />
    </svg>
  )
}

export function CheckIcon({
  width = 13,
  height = 11,
  strokeWidth = 2.4,
}: {
  width?: number
  height?: number
  strokeWidth?: number
}) {
  return (
    <svg width={width} height={height} viewBox="0 0 16 13" aria-hidden="true">
      <path
        d="M1.5 7l4.5 4.5L14.5 1.5"
        fill="none"
        stroke="currentColor"
        strokeWidth={strokeWidth}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}

export function SearchIcon() {
  return (
    <svg className="size-4 flex-none desk:size-[14px]" viewBox="0 0 15 15" aria-hidden="true">
      <circle cx="6.3" cy="6.3" r="5" fill="none" stroke="#8e8e93" strokeWidth="1.7" />
      <path d="M10 10l3.8 3.8" stroke="#8e8e93" strokeWidth="1.7" strokeLinecap="round" />
    </svg>
  )
}

export function ChevronIcon({ className }: { className?: string }) {
  return (
    <svg className={className} width="10" height="7" viewBox="0 0 10 7" aria-hidden="true">
      <path d="M1 1.2l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}

export function PlayIcon({ width, height }: { width: number; height: number }) {
  return (
    <svg width={width} height={height} viewBox="0 0 9 10" aria-hidden="true">
      <path d="M1 .8v8.4L8.2 5z" fill="#fff" />
    </svg>
  )
}

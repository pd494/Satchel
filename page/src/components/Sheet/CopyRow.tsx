import { Link } from "lucide-react"
import { toast } from "sonner"

import { GROUP_CLASS } from "@/components/Sheet/styles"

export function CopyRow({ text, value }: { text: string; value: string }) {
  function copy() {
    navigator.clipboard.writeText(value).then(
      () => toast("Link copied"),
      () => toast("Could not copy the link"),
    )
  }

  return (
    <div className={`${GROUP_CLASS} flex h-11 items-center gap-[11px] px-[13px] text-[15px]`}>
      <Link size={17} className="flex-none text-gray" aria-hidden />
      <span className="min-w-0 flex-1 truncate">{text}</span>
      <button className="rounded-[13px] bg-blue/12 px-3 py-[5px] text-[13px] font-semibold text-blue" onClick={copy}>
        Copy
      </button>
    </div>
  )
}

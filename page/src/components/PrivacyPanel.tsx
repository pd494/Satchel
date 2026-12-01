import { CheckIcon, KindIcon } from "@/components/icons"
import { useToast } from "@/components/Toast"
import { DrawerClose, DrawerTitle } from "@/components/ui/drawer"
import { cn } from "@/lib/utils"

const CHOICES = [
  { isPublic: false, name: "Private", note: "Only you, with a sign-in link" },
  { isPublic: true, name: "Public", note: "Anyone with the link" },
]

export function pageLinkText() {
  return location.host + location.pathname.replace(/\/$/, "")
}

function useCopyLink() {
  const showToast = useToast()
  return async function copyLink() {
    try {
      await navigator.clipboard.writeText(location.origin + location.pathname)
      showToast("Link copied")
    } catch {
      showToast("Could not copy the link")
    }
  }
}

function Choices({
  isPublic,
  onChange,
  layout,
}: {
  isPublic: boolean
  onChange: (next: boolean) => void
  layout: "sheet" | "popover"
}) {
  return CHOICES.map((choice, index) => {
    const selected = choice.isPublic === isPublic
    const check =
      layout === "sheet" ? (
        <span
          className={cn(
            "mt-[3px] w-4 flex-none text-blue transition-[opacity,scale] duration-[150ms,200ms] ease-soft",
            selected ? "scale-100 opacity-100" : "scale-[.7] opacity-0",
          )}
        >
          <CheckIcon width={16} height={13} strokeWidth={2.2} />
        </span>
      ) : (
        <span className={cn("mt-0.5 w-3.5 flex-none text-blue", selected ? "opacity-100" : "opacity-0")}>
          <CheckIcon />
        </span>
      )
    const body = (
      <div className="flex-1">
        <b className={cn("block font-medium", layout === "sheet" ? "text-[15px]" : "text-[13px]")}>
          {choice.name}
        </b>
        <small
          className={cn(
            "block text-gray",
            layout === "sheet" ? "mt-0.5 text-[12.5px] leading-[1.3]" : "mt-px text-[11.5px] leading-[1.3]",
          )}
        >
          {choice.note}
        </small>
      </div>
    )
    return (
      <button
        key={choice.name}
        className={cn(
          "flex w-full items-start gap-2.5 text-left",
          layout === "sheet"
            ? "relative px-[13px] py-[11px]"
            : "rounded-lg px-2.5 py-2 hover:bg-black/5",
          layout === "sheet" &&
            index > 0 &&
            "before:absolute before:top-0 before:right-0 before:left-[13px] before:h-[.5px] before:bg-[#c6c6c8] before:content-['']",
        )}
        onClick={() => onChange(choice.isPublic)}
      >
        {layout === "sheet" ? (
          <>
            {body}
            {check}
          </>
        ) : (
          <>
            {check}
            {body}
          </>
        )}
      </button>
    )
  })
}

export function PrivacySheetBody({
  isPublic,
  onChange,
}: {
  isPublic: boolean
  onChange: (next: boolean) => void
}) {
  const copyLink = useCopyLink()
  return (
    <div>
      <div className="mx-auto mt-1.5 h-[5px] w-9 rounded-[3px] bg-[#c7c7cc]" />
      <div className="flex items-center justify-between px-[18px] pt-2.5 text-[16px]">
        <span className="w-10" />
        <DrawerTitle className="font-semibold">Privacy</DrawerTitle>
        <DrawerClose className="font-semibold text-blue">Done</DrawerClose>
      </div>
      <div className="mx-8 mt-5 mb-[7px] text-[11.5px] tracking-[.04em] text-gray uppercase">
        Who can see your satchel
      </div>
      <div className="mx-3.5 mt-3.5 overflow-hidden rounded-[13px] bg-white">
        <Choices isPublic={isPublic} onChange={onChange} layout="sheet" />
      </div>
      <div className="mx-8 mt-[7px] text-[12px] leading-[1.35] text-gray">
        Visitors can look, but they cannot change anything.
      </div>
      <div className="mx-8 mt-5 mb-[7px] text-[11.5px] tracking-[.04em] text-gray uppercase">Your link</div>
      <div className="mx-3.5 mt-3.5 overflow-hidden rounded-[13px] bg-white">
        <div className="flex h-11 w-full items-center gap-[11px] px-[13px] text-[15px]">
          <span className="grid w-[22px] flex-none place-items-center text-gray">
            <KindIcon name="link" size={17} />
          </span>
          {pageLinkText()}
          <button
            className="ml-auto rounded-[13px] bg-blue/12 px-3 py-[5px] text-[13px] font-semibold text-blue"
            onClick={copyLink}
          >
            Copy
          </button>
        </div>
      </div>
      <div className="h-[calc(40px+var(--sb))]" />
    </div>
  )
}

export function PrivacyPopoverBody({
  isPublic,
  onChange,
}: {
  isPublic: boolean
  onChange: (next: boolean) => void
}) {
  const copyLink = useCopyLink()
  return (
    <>
      <h5 className="mx-2.5 my-1.5 text-[11px] font-semibold text-[#8e8e93]">Who can see your satchel</h5>
      <Choices isPublic={isPublic} onChange={onChange} layout="popover" />
      <div className="mx-1 mt-1.5 mb-1 flex items-center gap-2 rounded-lg bg-white px-2.5 py-2 text-[12.5px] shadow-[0_0_0_.5px_rgba(0,0,0,.08)]">
        <KindIcon name="link" size={14} />
        <span className="min-w-0 flex-1 truncate">{pageLinkText()}</span>
        <button
          className="rounded-[10px] bg-blue/12 px-2.5 py-[3px] text-[12px] font-semibold text-blue"
          onClick={copyLink}
        >
          Copy
        </button>
      </div>
    </>
  )
}

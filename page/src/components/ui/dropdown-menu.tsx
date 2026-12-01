import type { ComponentProps } from "react"
import { DropdownMenu as DropdownMenuPrimitive } from "radix-ui"

import { cn } from "@/lib/utils"

function DropdownMenu(props: ComponentProps<typeof DropdownMenuPrimitive.Root>) {
  return <DropdownMenuPrimitive.Root {...props} />
}

function DropdownMenuTrigger(props: ComponentProps<typeof DropdownMenuPrimitive.Trigger>) {
  return <DropdownMenuPrimitive.Trigger {...props} />
}

function DropdownMenuContent({
  className,
  sideOffset = 8,
  align = "end",
  ...props
}: ComponentProps<typeof DropdownMenuPrimitive.Content>) {
  return (
    <DropdownMenuPrimitive.Portal>
      <DropdownMenuPrimitive.Content
        sideOffset={sideOffset}
        align={align}
        className={cn(
          "z-30 w-[280px] max-h-[min(470px,calc(100vh-120px))] origin-top-right overflow-y-auto overscroll-contain rounded-2xl bg-[rgba(250,250,250,.82)] shadow-[0_12px_40px_rgba(0,0,0,.18),0_0_0_.5px_rgba(0,0,0,.08)] outline-none backdrop-blur-[20px] backdrop-saturate-[190%] [scrollbar-width:none]",
          "data-[state=open]:animate-pop-in data-[state=closed]:animate-pop-out",
          "desk:w-[268px] desk:max-h-[min(520px,calc(100vh-120px))] desk:rounded-xl desk:bg-[rgba(246,246,248,.92)] desk:p-[5px] desk:shadow-[0_12px_40px_rgba(0,0,0,.18),0_0_0_.5px_rgba(0,0,0,.1)] desk:backdrop-saturate-[180%]",
          className,
        )}
        {...props}
      />
    </DropdownMenuPrimitive.Portal>
  )
}

function DropdownMenuItem({
  className,
  ...props
}: ComponentProps<typeof DropdownMenuPrimitive.Item>) {
  return (
    <DropdownMenuPrimitive.Item
      className={cn("block w-full cursor-pointer text-left outline-none", className)}
      {...props}
    />
  )
}

function DropdownMenuCheckboxItem({
  className,
  children,
  indicator,
  ...props
}: ComponentProps<typeof DropdownMenuPrimitive.CheckboxItem> & { indicator: React.ReactNode }) {
  return (
    <DropdownMenuPrimitive.CheckboxItem
      className={cn(
        "group relative flex h-[41px] w-full cursor-pointer items-center gap-[11px] px-[14px] text-left text-[15px] outline-none data-[highlighted]:bg-black/[.06]",
        "desk:h-7 desk:gap-[9px] desk:rounded-[6px] desk:px-[9px] desk:text-[13px] desk:data-[highlighted]:bg-blue desk:data-[highlighted]:text-white",
        className,
      )}
      {...props}
    >
      <span className="w-[14px] flex-none text-blue group-data-[highlighted]:desk:text-white desk:w-[13px]">
        <DropdownMenuPrimitive.ItemIndicator>{indicator}</DropdownMenuPrimitive.ItemIndicator>
      </span>
      {children}
    </DropdownMenuPrimitive.CheckboxItem>
  )
}

export {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuCheckboxItem,
}

import type { ComponentProps } from "react"
import { Drawer as DrawerPrimitive } from "vaul"

import { cn } from "@/lib/utils"

function Drawer(props: ComponentProps<typeof DrawerPrimitive.Root>) {
  return <DrawerPrimitive.Root {...props} />
}

function DrawerClose(props: ComponentProps<typeof DrawerPrimitive.Close>) {
  return <DrawerPrimitive.Close {...props} />
}

function DrawerTitle(props: ComponentProps<typeof DrawerPrimitive.Title>) {
  return <DrawerPrimitive.Title {...props} />
}

function DrawerContent({
  className,
  ...props
}: ComponentProps<typeof DrawerPrimitive.Content>) {
  return (
    <DrawerPrimitive.Portal>
      <DrawerPrimitive.Overlay className="fixed inset-0 z-20 bg-black/40" />
      <DrawerPrimitive.Content
        aria-describedby={undefined}
        className={cn(
          "fixed inset-x-0 top-[62px] bottom-0 z-25 overflow-y-auto overscroll-contain rounded-t-2xl bg-[#f2f2f7] outline-none [--behind:#f2f2f7] [scrollbar-width:none]",
          className,
        )}
        {...props}
      />
    </DrawerPrimitive.Portal>
  )
}

export { Drawer, DrawerClose, DrawerContent, DrawerTitle }

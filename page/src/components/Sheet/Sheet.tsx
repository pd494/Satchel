import { Dialog } from "radix-ui"
import type { ReactNode } from "react"
import { Drawer } from "vaul"

const CLOSE_CLASS = "font-semibold text-blue"

export function Sheet({
  desktop,
  open,
  onOpenChange,
  title,
  children,
}: {
  desktop: boolean
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  children: ReactNode
}) {
  if (desktop) {
    return (
      <Dialog.Root open={open} onOpenChange={onOpenChange}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-20 bg-black/[.22] data-[state=closed]:animate-fade-out data-[state=open]:animate-fade-in" />
          <Dialog.Content
            aria-describedby={undefined}
            className="fixed top-1/2 left-1/2 z-25 max-h-[min(600px,calc(100%-40px))] w-[640px] max-w-[calc(100%-32px)] -translate-1/2 overflow-y-auto rounded-[14px] bg-sheet p-5 [--behind:var(--color-sheet)] shadow-[0_0_0_.5px_rgba(0,0,0,.15),0_28px_60px_rgba(0,0,0,.22)] outline-none data-[state=closed]:animate-dialog-out data-[state=open]:animate-dialog-in"
          >
            <header className="mb-3 flex justify-between">
              <Dialog.Title className="font-semibold">{title}</Dialog.Title>
              <Dialog.Close className={CLOSE_CLASS}>Done</Dialog.Close>
            </header>
            {children}
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    )
  }
  return (
    <Drawer.Root open={open} onOpenChange={onOpenChange} shouldScaleBackground>
      <Drawer.Portal>
        <Drawer.Overlay className="fixed inset-0 z-20 bg-black/40" />
        <Drawer.Content
          aria-describedby={undefined}
          className="fixed inset-x-0 top-[62px] bottom-0 z-25 overflow-y-auto rounded-t-2xl bg-sheet px-4 [--behind:var(--color-sheet)] pb-[calc(40px+var(--sb))] outline-none"
        >
          <Drawer.Handle className="mt-1.5" />
          <header className="my-3 flex justify-between text-[16px]">
            <Drawer.Title className="font-semibold">{title}</Drawer.Title>
            <Drawer.Close className={CLOSE_CLASS}>Done</Drawer.Close>
          </header>
          {children}
        </Drawer.Content>
      </Drawer.Portal>
    </Drawer.Root>
  )
}

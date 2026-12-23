import { useMutation, useQuery } from "@tanstack/react-query"
import { Blocks, Link } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { Sheet } from "@/components/Sheet/Sheet"
import type { ConnectedApp } from "@/model/api"
import { Page } from "@/model/page"
import { Queries } from "@/model/queries"

const GROUP_CLASS = "overflow-hidden rounded-[13px] bg-white"
const HEADING_CLASS = "mx-4 mt-5 mb-[7px] text-[11.5px] tracking-[.04em] text-gray uppercase"
const NOTE_CLASS = "mx-4 mt-[7px] text-[12px] text-gray"

function connectedOn(app: ConnectedApp) {
  return new Date(app.connected_at * 1000).toLocaleDateString("en-US", { month: "short", day: "numeric" })
}

export function Apps({ desktop }: { desktop: boolean }) {
  const [open, setOpen] = useState(false)
  const apps = useQuery({ ...Queries.apps, enabled: open })
  const disconnection = useMutation(Queries.disconnectApp)

  function disconnect(app: ConnectedApp) {
    disconnection.mutate(app.id, {
      onSuccess: () => toast(`${app.name} is disconnected`),
      onError: () => toast("Could not disconnect that. Try again."),
    })
  }

  function copyUrl() {
    navigator.clipboard.writeText(Page.MCP_URL).then(
      () => toast("URL copied"),
      () => toast("Could not copy the URL"),
    )
  }

  return (
    <>
      <button
        className="flex h-8 items-center gap-1.5 rounded-lg bg-[rgba(118,118,128,.12)] px-3 text-[13px] font-semibold transition-transform duration-150 ease-soft active:scale-[.97]"
        onClick={() => setOpen(true)}
      >
        <Blocks size={14} aria-hidden />
        <span className="max-md:sr-only">Apps</span>
      </button>
      <Sheet desktop={desktop} open={open} onOpenChange={setOpen} title="Apps">
        <h3 className={HEADING_CLASS}>Connect an app</h3>
        <div className={`${GROUP_CLASS} flex h-11 items-center gap-[11px] px-[13px] text-[15px]`}>
          <Link size={17} className="flex-none text-gray" aria-hidden />
          <span className="min-w-0 flex-1 truncate">{Page.MCP_URL}</span>
          <button className="rounded-[13px] bg-blue/12 px-3 py-[5px] text-[13px] font-semibold text-blue" onClick={copyUrl}>
            Copy
          </button>
        </div>
        <p className={NOTE_CLASS}>
          In Claude, ChatGPT, Grok, or another app, add a custom connector with this URL. The app can then search and save
          here. It cannot read your chat with Satchel or delete anything.
        </p>
        <h3 className={HEADING_CLASS}>Connected</h3>
        <div className={GROUP_CLASS}>
          {apps.data?.map((app) => (
            <div key={app.id} className="flex items-center gap-2.5 border-b-[.5px] border-[#c6c6c8] px-[13px] py-[11px] last:border-0">
              <span className="min-w-0 flex-1">
                <b className="block truncate text-[15px] font-medium">{app.name}</b>
                <small className="block truncate text-[12.5px] text-gray">
                  {app.place} · {connectedOn(app)}
                </small>
              </span>
              <button
                className="rounded-[13px] bg-red/10 px-3 py-[5px] text-[13px] font-semibold text-red disabled:opacity-60"
                disabled={disconnection.isPending}
                onClick={() => disconnect(app)}
              >
                Disconnect
              </button>
            </div>
          ))}
          {apps.data?.length ? null : (
            <p className="px-[13px] py-[11px] text-[15px] text-gray">
              {apps.isError ? "Could not load your apps." : apps.isPending ? "Loading…" : "No apps yet"}
            </p>
          )}
        </div>
      </Sheet>
    </>
  )
}

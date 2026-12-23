import { useMutation, useQuery } from "@tanstack/react-query"
import { Blocks } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { CopyRow } from "@/components/Sheet/CopyRow"
import { Sheet } from "@/components/Sheet/Sheet"
import { GROUP_CLASS, HEADER_BUTTON_CLASS, HEADING_CLASS, NOTE_CLASS } from "@/components/Sheet/styles"
import type { ConnectedApp } from "@/model/api"
import { Page } from "@/model/page"
import { Queries } from "@/model/queries"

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

  return (
    <>
      <button
        className={HEADER_BUTTON_CLASS}
        onClick={() => setOpen(true)}
      >
        <Blocks size={14} aria-hidden />
        <span className={desktop ? "" : "sr-only"}>Apps</span>
      </button>
      <Sheet desktop={desktop} open={open} onOpenChange={setOpen} title="Apps">
        <h3 className={HEADING_CLASS}>Connect an app</h3>
        <CopyRow text={Page.MCP_URL} value={Page.MCP_URL} />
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

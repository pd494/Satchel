import { useMutation, useQuery } from "@tanstack/react-query"
import { toast } from "sonner"

import { Notice } from "@/components/Notice/Notice"
import { Page } from "@/model/page"
import { Queries } from "@/model/queries"

const BUTTON_CLASS =
  "flex h-11 w-full items-center justify-center rounded-[12px] text-[15px] font-semibold transition-transform duration-150 ease-soft active:scale-[.97] disabled:opacity-60"

export function Connect() {
  // The sign-in link opens in another tab, so this one checks until the user is signed in.
  const access = useQuery({
    ...Queries.access,
    refetchInterval: ({ state }) => (state.data?.status === "found" && !state.data.signedIn ? 3_000 : false),
  })
  const request = useQuery(Queries.accessRequest)
  const allowing = useMutation(Queries.allowApp)

  if (request.isError) return <Notice locked={false} head="Could not load this." rest="Reload the page to try again." />
  if (request.isPending) return null
  if (request.data.status === "invalid") {
    return <Notice locked={false} head="This app sent a bad link." rest={`Connect again from the app. (${request.data.error})`} />
  }
  if (access.data?.status !== "found" || !access.data.signedIn) {
    return (
      <Notice
        locked
        head={`Sign in to connect ${request.data.name}.`}
        rest="Text Satchel “send me my page” and open the link in this browser. Then come back to this tab."
      />
    )
  }

  const { name, place, denyUrl } = request.data

  function allow() {
    allowing.mutate(undefined, {
      onSuccess: (url) => location.assign(url),
      onError: () => toast("Could not connect that. Try again."),
    })
  }

  return (
    <main className="flex h-full flex-col items-center justify-center bg-white px-6">
      <title>{`Connect ${name}`}</title>
      <img className="size-16 rounded-full object-cover" src="/avatar.png" alt="" />
      <h1 className="mt-4 max-w-[340px] text-center font-gs text-[26px] leading-[1.1] font-bold tracking-[-.03em] [overflow-wrap:anywhere]">
        Connect {name} to {Page.TITLE}?
      </h1>
      <p className="mt-2 max-w-[340px] text-center text-[14px] text-gray [overflow-wrap:anywhere]">
        Your saves will go to <b className="font-semibold text-ink">{place}</b>. Allow this only if you started it there.
      </p>
      <ul className="mt-5 w-full max-w-[340px] rounded-[13px] bg-tint px-4 py-3 text-[14px] leading-[1.6]">
        <li>It can search your saved links, files, and notes.</li>
        <li>It can save new links and notes.</li>
        <li>It cannot read your chat with Satchel or delete anything.</li>
      </ul>
      <div className="mt-5 flex w-full max-w-[340px] flex-col gap-2">
        <button className={`${BUTTON_CLASS} bg-blue text-white`} disabled={allowing.isPending || allowing.isSuccess} onClick={allow}>
          Allow
        </button>
        <a className={`${BUTTON_CLASS} bg-tint`} href={denyUrl}>
          Cancel
        </a>
      </div>
      <p className="mt-4 max-w-[340px] text-center text-[12px] text-gray">
        You can disconnect it on your page, under Apps. It may keep what it already read.
      </p>
    </main>
  )
}

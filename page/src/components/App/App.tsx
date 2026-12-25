import { useQuery } from "@tanstack/react-query"

import { Board } from "@/components/Board/Board"
import { Connect } from "@/components/Connect/Connect"
import { Notice } from "@/components/Notice/Notice"
import { Page } from "@/model/page"
import { Queries } from "@/model/queries"

export function App() {
  const access = useQuery(Queries.access)

  if (access.isPending) return null
  if (access.isError || access.data.status === "missing") {
    return <Notice locked={false} head="No satchel here." />
  }
  if (Page.IS_CONNECT) return <Connect />
  const { isPublic, signedIn, canView, signInFailed } = access.data
  return (
    <>
      <title>{Page.TITLE}</title>
      {canView ? (
        <Board isPublic={isPublic} signedIn={signedIn} />
      ) : signInFailed ? (
        <Notice
          locked
          head="That sign-in link expired or was already used."
          rest="Text Satchel “send me my page” for a new one."
        />
      ) : (
        <Notice locked head="This page is private." rest="Text Satchel “send me my page” to get a sign-in link." />
      )}
    </>
  )
}

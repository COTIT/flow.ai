import type { TranscriptRow } from "@sayla/voice/lib/helpers"

/** Keep prior turns in history, including late tool replies to an earlier request. */
export function currentAnswer(rows: TranscriptRow[]) {
  const newestFirst = [...rows].reverse()
  const end = newestFirst.findIndex((row) => row.role === "user")
  const request = newestFirst[end]?.requestId
  const turn = newestFirst.slice(0, end < 0 ? rows.length : end).filter(
    (row) => !row.historical && (!request || !row.requestId || row.requestId === request)
  )
  return {
    result: turn.find((row) => row.role === "result" && row.views?.length),
    links: turn.filter((row) => row.role === "link" && row.href).reverse(),
  }
}

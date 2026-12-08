/** Suggested matches (group parties' links) still waiting for a person to confirm or reject. */
export function suggestedLinks(
  parties: readonly { links: readonly { status: string }[] }[]
): number {
  return parties.reduce(
    (n, p) => n + p.links.filter((l) => l.status === "suggested").length,
    0
  )
}

// Help eval: how-to questions in en/nl/sw → the server's help answer (deterministic, no provider).
// Proves what discovery returns for `help: <question>`; that the live agent asks it is a native check.
import { describe, expect, it } from "vitest"
import dataset from "./fixtures.json"
import { describeHelp } from "../../lib/voice/capabilities.server"

const permissions = dataset.helpPermissions as Record<string, string[]>
const live =
  /\b(is|are|zijn|is er|imeunganishwa|zimeunganishwa) (live|connected|verbonden|running)\b/i

describe.each(dataset.helpCases)("$id", (item) => {
  it.each(["en", "nl", "sw"] as const)("%s", (language) => {
    const help = describeHelp(
      item.commands[language],
      permissions[item.permissions]!,
      language
    )
    expect(help.topic).toBe(item.expect.topic)
    expect(help.allowed).toBe(item.expect.allowed)
    // A how-to offers no business tool unless the topic is a read the user can run now.
    expect(help.tools.map((tool) => tool.id)).toEqual(item.expect.tools)
    if (!item.expect.allowed) expect(help).not.toHaveProperty("office")
    if ("neverClaims" in item.expect)
      expect(
        `${help.answer} ${"office" in help ? help.office : ""}`
      ).not.toMatch(live)
  })
})

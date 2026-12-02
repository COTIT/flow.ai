import { renderToStaticMarkup } from "react-dom/server"
import { describe, expect, it } from "vitest"

import { ConfirmDialog } from "./confirm-dialog"

const dialog = (props: { busy?: boolean; disabled?: boolean }) =>
  renderToStaticMarkup(
    <ConfirmDialog
      trigger="Delete"
      title="Delete it?"
      description="This cannot be undone."
      confirm="Delete"
      cancel="Cancel"
      onConfirm={() => {}}
      {...props}
    />
  )

describe("ConfirmDialog trigger", () => {
  // Focus returns to the trigger when the dialog closes; a natively disabled one drops it to <body>.
  it("stays focusable while busy and says so", () => {
    const out = dialog({ busy: true })
    expect(out).toContain('aria-busy="true"')
    expect(out).toContain('aria-disabled="true"')
    expect(out).not.toMatch(/<button[^>]* disabled=""/)
  })

  it("is not busy when only disabled", () => {
    const out = dialog({ disabled: true })
    expect(out).toContain('aria-disabled="true"')
    expect(out).not.toContain("aria-busy=")
  })

  it("is plainly enabled otherwise", () => {
    const out = dialog({})
    expect(out).not.toContain('aria-disabled="true"')
    expect(out).not.toContain("aria-busy=")
  })
})

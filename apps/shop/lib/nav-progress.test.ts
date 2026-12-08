import { describe, expect, it } from "vitest"
import {
  changesPage,
  clickStarts,
  holdNavProgress,
  navHeld,
} from "./nav-progress"

const here = new URL("https://shop.test/shop?category=coffee#top")
const click = {
  button: 0,
  metaKey: false,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  defaultPrevented: false,
}
const link = (href: string, attrs: Record<string, string> = {}) => ({
  href: new URL(href, here).href,
  target: attrs.target ?? "",
  hasAttribute: (name: string) => name in attrs,
})

describe("nav progress click filter", () => {
  it("starts on a plain click to another in-shop page", () => {
    expect(clickStarts(click, link("/products/one"), here)).toBe(true)
    expect(clickStarts(click, link("/shop?category=honey"), here)).toBe(true)
    expect(clickStarts(click, link("/shop", { target: "_self" }), here)).toBe(
      true
    )
  })

  it("ignores new-tab, modifier, non-left and handled clicks", () => {
    const to = link("/products/one")
    for (const key of ["metaKey", "ctrlKey", "shiftKey", "altKey"] as const)
      expect(clickStarts({ ...click, [key]: true }, to, here)).toBe(false)
    expect(clickStarts({ ...click, button: 1 }, to, here)).toBe(false)
    expect(clickStarts({ ...click, defaultPrevented: true }, to, here)).toBe(
      false
    )
    expect(
      clickStarts(click, link("/products/one", { target: "_blank" }), here)
    ).toBe(false)
  })

  it("ignores external links, downloads and same-page links", () => {
    expect(clickStarts(click, link("https://provider.test/pay"), here)).toBe(
      false
    )
    expect(clickStarts(click, link("mailto:hello@shop.test"), here)).toBe(false)
    expect(
      clickStarts(click, link("/products/one/image", { download: "" }), here)
    ).toBe(false)
    expect(clickStarts(click, link("#reviews"), here)).toBe(false)
    expect(clickStarts(click, link("/shop?category=coffee"), here)).toBe(false)
  })

  it("treats only a new path or query as a page change", () => {
    expect(changesPage(new URL("https://shop.test/shop?q=tea"), here)).toBe(
      true
    )
    expect(
      changesPage(new URL("https://shop.test/shop?category=coffee#x"), here)
    ).toBe(false)
    expect(changesPage(new URL("https://other.test/shop"), here)).toBe(false)
  })

  it("stays busy while any hold is mounted", () => {
    const a = holdNavProgress()
    const b = holdNavProgress()
    a()
    expect(navHeld()).toBe(true)
    b()
    b() // a second release must not go below zero
    expect(navHeld()).toBe(false)
  })
})

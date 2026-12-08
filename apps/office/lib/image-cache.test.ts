import { describe, expect, it } from "vitest"
import { fitWithin, stableKey } from "./image-cache"

describe("stableKey", () => {
  const object =
    "https://s3.eu-central-003.backblazeb2.com/bucket/genesy/w1/honey.jpg"

  it("matches two signed links of one stored file", () => {
    const a = `${object}?X-Amz-Date=20261208T120000Z&X-Amz-Signature=aaa`
    const b = `${object}?X-Amz-Date=20261208T130000Z&X-Amz-Signature=bbb`
    expect(stableKey(a, "thumb")).toBe(stableKey(b, "thumb"))
  })

  it("keeps different files and different sizes apart", () => {
    expect(stableKey(`${object}?s=1`, "thumb")).not.toBe(
      stableKey(object.replace("honey", "wax") + "?s=1", "thumb")
    )
    expect(stableKey(object, "thumb")).not.toBe(stableKey(object, "full"))
  })

  it("skips links that are not http(s): data and blob URLs are already local", () => {
    expect(stableKey("data:image/gif;base64,R0lGOD", "thumb")).toBeNull()
    expect(stableKey("blob:https://office.genesy.app/1-2", "thumb")).toBeNull()
    expect(stableKey("not a url", "thumb")).toBeNull()
  })
})

describe("fitWithin", () => {
  it("scales the longest side down to the limit, keeping the shape", () => {
    expect(fitWithin(4000, 3000, 160)).toEqual({ width: 160, height: 120 })
    expect(fitWithin(3000, 4000, 1600)).toEqual({ width: 1200, height: 1600 })
  })

  it("never scales up a small picture", () => {
    expect(fitWithin(100, 80, 160)).toEqual({ width: 100, height: 80 })
  })

  it("keeps at least one pixel on a very thin picture", () => {
    expect(fitWithin(10000, 10, 160)).toEqual({ width: 160, height: 1 })
  })
})

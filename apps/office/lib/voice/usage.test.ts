import { afterEach, expect, it, vi } from "vitest"
import { reserveUsage } from "./usage"

const query = vi.hoisted(() => vi.fn())
vi.mock("./checkpoint", () => ({ checkpointPool: async () => ({ query }) }))
const actor = { workspaceId: "workspace", userId: "member", language: "en" }
afterEach(() => {
  vi.resetAllMocks()
  vi.unstubAllEnvs()
})

it("requires server-confirmed membership before counting", async () => {
  await expect(
    reserveUsage({ ...actor, userId: undefined }, "tool")
  ).rejects.toMatchObject({ status: 503 })
  expect(query).not.toHaveBeenCalled()
})
it("uses scoped counters without storing identifiers", async () => {
  query.mockResolvedValue({ rows: [{ retry: 0 }] })
  await reserveUsage(actor, "tool")
  const first = query.mock.calls[0]![1]
  expect(JSON.stringify(first)).not.toMatch(/member|workspace/)
  await reserveUsage({ ...actor, workspaceId: "other" }, "tool")
  expect(query.mock.calls[1]![1]).not.toEqual(first)
})
it("returns retry time and refuses malformed limits before charging", async () => {
  query.mockResolvedValue({ rows: [{ retry: 17 }] })
  await expect(reserveUsage(actor, "session")).rejects.toMatchObject({
    status: 429,
    retryAfter: 17,
  })
  vi.stubEnv("ASSISTANT_DAILY_SESSIONS", "-1")
  await expect(reserveUsage(actor, "session")).rejects.toMatchObject({
    status: 503,
  })
  expect(query).toHaveBeenCalledTimes(1)
})

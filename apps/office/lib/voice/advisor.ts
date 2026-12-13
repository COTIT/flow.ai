import "server-only"
import { randomUUID } from "node:crypto"
import { Annotation, END, START, StateGraph } from "@langchain/langgraph"
import {
  getOperation,
  isToolAllowed,
  prepareAction,
  type PreparedAction,
} from "./catalog"
import { VoiceError, type VoiceContext, type Outcome } from "./server"
import { executeAction } from "./workflow"

type Result = { operation: string; status: string; data?: unknown }
type Step = { operation: string; action?: PreparedAction; status?: string }
const state = Annotation.Root({
  plan: Annotation<Step[]>(),
  evidence: Annotation<Result[]>(),
  answer: Annotation<Outcome>(),
})

const supportingReads = new Set([
  "invoices_list",
  "invoices_get",
  "shipments_list",
  "shipments_get",
  "orders_list",
  "orders_get",
  "orders_top_customers",
  "products_top_sellers",
  "products_price_history",
  "products_sale_statics",
  "stock_list",
  "stock_negative",
  "stock_movements",
  "relations_financial_summary",
])
const financialRead =
  /^(accounting_|supplier_|purchase_|sales_returns_|stocktakes_|tax_profiles_|orders_sales_|attention_)/
const object = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === "object" && !Array.isArray(value)

// Only the catalog can supply a method, route or workspace. A denied branch never reaches fetch.
export function planReads(input: unknown, context: VoiceContext): Step[] {
  if (!Array.isArray(input) || input.length < 1 || input.length > 6)
    throw new VoiceError("Ask for one to six financial lookups at once.")
  return input.map((request) => {
    if (!object(request) || typeof request.operationId !== "string")
      return { operation: "invalid", status: "invalid" }
    const operation = request.operationId
    const tool = getOperation(operation)
    if (
      !tool ||
      (!financialRead.test(operation) && !supportingReads.has(operation)) ||
      tool.method !== "GET" ||
      tool.write ||
      tool.disposition !== "execute" ||
      !isToolAllowed(tool, context.permissions)
    )
      return { operation: "restricted", status: "denied" }
    try {
      const action = prepareAction(
        operation,
        request.arguments ?? {},
        context.workspaceId
      )
      if (action.attachments || action.body)
        return { operation, status: "invalid" }
      return { operation, action }
    } catch {
      return { operation, status: "invalid" }
    }
  })
}

// Per invocation only. Keep credentials out of graph state and financial data out of checkpoints.
export async function advise(
  input: unknown,
  context: VoiceContext,
  run = executeAction
) {
  const graph = new StateGraph(state)
    .addNode("authorize", () => ({ plan: planReads(input, context) }))
    .addNode("read", async ({ plan }) => {
      const pending = new Map<string, Promise<Outcome>>()
      const evidence: Result[] = []
      for (let i = 0; i < plan.length; i += 3) {
        const batch = plan
          .slice(i, i + 3)
          .map(async ({ operation, action, status }): Promise<Result> => {
            if (!action) return { operation, status: status ?? "invalid" }
            const url = new URL(action.path, "https://workspace.invalid")
            url.searchParams.sort()
            const key = url.href
            let task = pending.get(key)
            if (!task) {
              task = run(action, context, randomUUID()).catch((): Outcome => ({
                status: "failed",
              }))
              pending.set(key, task)
            }
            const outcome = await task
            if (outcome.status !== "completed")
              return { operation, status: "unavailable" }
            if (
              operation === "attention_advisor" &&
              object(outcome.data) &&
              outcome.data.data === null
            )
              return { operation, status: "disabled" }
            return { operation, status: "completed", data: outcome.data }
          })
        evidence.push(...(await Promise.all(batch)))
      }
      return { evidence }
    })
    .addNode("reconcile", ({ evidence }) => {
      const completed = evidence.filter((e) => e.status === "completed").length
      const answer: Outcome = {
        status:
          completed === evidence.length
            ? "completed"
            : completed
              ? "partial"
              : "failed",
        data: { evidence },
        message:
          "Answer each part separately. Denied means no access. Disabled means monitoring is off, not that there are no issues. Unknown amounts are not zero. Cite periods, currency and evidence. Recommend the next review. Never sum overlapping exposures.",
      }
      return { answer }
    })
    .addEdge(START, "authorize")
    .addEdge("authorize", "read")
    .addEdge("read", "reconcile")
    .addEdge("reconcile", END)
    .compile()
  return (await graph.invoke({})).answer
}

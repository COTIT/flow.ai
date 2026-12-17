import { exchange } from "@/lib/mcp/oauth"
export function POST(request: Request) {
  return exchange(request, true)
}

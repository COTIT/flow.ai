import { connection } from "next/server"

import { exactOrigin } from "@/lib/links"
import { Intercompany } from "./intercompany"

/** Read per request: entity setup opens in Office, whose address differs per environment. */
export default async function IntercompanyPage() {
  await connection()
  return (
    <Intercompany office={exactOrigin(process.env.OFFICE_PUBLIC_URL) ?? null} />
  )
}

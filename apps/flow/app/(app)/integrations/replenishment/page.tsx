import { connection } from "next/server"

import { exactOrigin } from "@/lib/links"
import { Replenishment } from "./replenishment"

/** Read per request: a new purchase order opens in Office, whose address differs per environment. */
export default async function ReplenishmentPage() {
  await connection()
  return (
    <Replenishment
      office={exactOrigin(process.env.OFFICE_PUBLIC_URL) ?? null}
    />
  )
}

import { writeFileSync } from "node:fs"
import { partner } from "./partner.mjs"

writeFileSync(
  new URL("../public/sayla-storefront.json", import.meta.url),
  partner()
)

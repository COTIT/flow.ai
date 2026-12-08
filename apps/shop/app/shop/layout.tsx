import { readRequestedCatalogue } from "@/lib/catalogue"

/**
 * Sits above loading.tsx: a full load streams (status 200 sent) once that boundary renders,
 * so the catalogue is read here first and an outage keeps its real 5xx status. The page
 * reuses this read (React cache).
 */
export default async function ShopLayout({
  children,
}: {
  children: React.ReactNode
}) {
  await readRequestedCatalogue()
  return children
}

import { listCategories, listProducts } from "@/lib/storefront"

/**
 * Sits above loading.tsx: a full load streams (status 200 sent) once that boundary renders,
 * so the catalogue API is read here first and an outage keeps its real 5xx status. Same
 * reads as the home page (React cache).
 */
export default async function HomeLayout({
  children,
}: {
  children: React.ReactNode
}) {
  await Promise.all([listCategories(), listProducts(1)])
  return children
}

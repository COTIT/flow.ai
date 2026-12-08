import { getProduct } from "@/lib/storefront"

/**
 * Sits above loading.tsx: a full load streams once that boundary renders, so the product
 * is read here first and a missing one (or a failing API) keeps its real 404 / 5xx status.
 * Same per-request read as the page (React cache), so no extra call.
 */
export default async function ProductLayout({
  children,
  params,
}: {
  children: React.ReactNode
  params: Promise<{ id: string }>
}) {
  await getProduct((await params).id)
  return children
}

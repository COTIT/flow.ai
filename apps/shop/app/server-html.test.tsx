import type { StorefrontProduct } from "@verzo/api-client/model"
import { renderToStaticMarkup } from "react-dom/server"
import { beforeEach, describe, expect, it, vi } from "vitest"

// The page server HTML is what crawlers read without scripts: it must keep the names
// and the JSON-LD, and the shared views must render the same markup from saved data.
const mocks = vi.hoisted(() => ({
  listCategories: vi.fn(),
  listProducts: vi.fn(),
  getProduct: vi.fn(),
  getLot: vi.fn(),
}))
vi.mock("@/lib/shop-scope", () => ({
  getShop: async () => null,
  getShopBase: async () => "",
}))
vi.mock("@/lib/storefront", () => mocks)
const t = Object.assign((key: string) => key, { raw: () => [] })
vi.mock("next-intl/server", () => ({
  getLocale: async () => "en",
  getTranslations: async () => t,
}))
vi.mock("next-intl", () => ({
  useLocale: () => "en",
  useTranslations: () => t,
}))
vi.mock("next/navigation", () => ({ notFound: vi.fn(), redirect: vi.fn() }))
vi.mock("@/components/shop-link", () => ({
  default: (props: React.ComponentProps<"a">) => <a {...props} />,
}))
vi.mock("@/components/shop-json-ld", () => ({
  ShopJsonLd: ({ data }: { data: object }) => (
    <script
      type="application/ld+json"
      dangerouslySetInnerHTML={{ __html: JSON.stringify(data) }}
    />
  ),
}))
vi.mock("@/components/add-to-cart", () => ({
  AddToCart: ({ cached }: { cached?: boolean }) => (
    <button disabled={cached}>add</button>
  ),
}))

import { CatalogueView } from "@/components/catalogue-view"
import { ProductView } from "@/components/product-view"
import ProductPage from "./products/[id]/page"
import ShopPage from "./shop/page"

const product: StorefrontProduct = {
  id: "c1000000-0000-4000-8000-000000000002",
  name: "Wild Forest Honey",
  brand: null,
  type: "physical",
  short_description: "Raw honey from Ilundo",
  description: "A jar of honey",
  ean13: null,
  barcode: null,
  price_gross: 750,
  price_net: 500,
  currency: "USD",
  currency_decimals: 2,
  available_stock: "20",
  stock_status: "in_stock",
  labels: [],
  category: { id: "c2000000-0000-4000-8000-000000000002", name: "Pantry" },
  passport: null,
  images: [],
  variants: [],
}

beforeEach(() => {
  vi.stubEnv("SITE_URL", "https://shop.example")
  mocks.listCategories.mockResolvedValue([])
  mocks.listProducts.mockResolvedValue({
    data: [product],
    meta: { current_page: 1, last_page: 1, total: 1 },
  })
  mocks.getProduct.mockResolvedValue(product)
})

const html = async (page: Promise<React.ReactNode>) =>
  renderToStaticMarkup(await page)

describe("server HTML for crawlers", () => {
  it("keeps the catalogue's product names and matches the shared view", async () => {
    const page = await html(ShopPage({ searchParams: Promise.resolve({}) }))
    expect(page).toContain("Wild Forest Honey")
    expect(page).toContain(`href="/products/${product.id}"`)

    const view = renderToStaticMarkup(
      <CatalogueView
        data={{
          categories: [],
          unknown: false,
          products: await mocks.listProducts.mock.results[0]!.value,
          shopName: null,
        }}
      />
    )
    expect(page).toBe(view)
  })

  it("keeps the product's name and JSON-LD, and the saved view disables buying", async () => {
    const page = await html(
      ProductPage({ params: Promise.resolve({ id: product.id }) })
    )
    expect(page).toContain("<h1")
    expect(page).toContain("Wild Forest Honey")
    const jsonLd = page.match(
      /<script type="application\/ld\+json">(.*?)<\/script>/
    )?.[1]
    expect(JSON.parse(jsonLd!)["@graph"]).toContainEqual(
      expect.objectContaining({ "@type": "Product", name: "Wild Forest Honey" })
    )
    expect(page).toContain("<button>add</button>")

    const live = renderToStaticMarkup(
      <ProductView data={{ product, lot: null }} base="" />
    )
    expect(page.endsWith(live)).toBe(true)
    const saved = renderToStaticMarkup(
      <ProductView data={{ product, lot: null }} base="" cached />
    )
    expect(saved).toContain('<button disabled="">add</button>')
  })
})

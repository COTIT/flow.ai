import { locales, type Locale } from "@sayla/i18n/locales"
import type en from "@/messages/en.json"

export type Lang = Locale
export type Text = typeof en.copy
export type Tour = typeof en.tour
export const languages = { en: "English", nl: "Nederlands", sw: "Kiswahili" }
export const products = ["flow", "till", "shop", "api"] as const
export type Product = (typeof products)[number]
export type Page = Product | "home"
export const names = { flow: "Flow", till: "Till", shop: "Shop", api: "API" }
export const pages: Page[] = ["home", ...products]
export const paths = Object.fromEntries(
  locales.map((locale) => [
    locale,
    Object.fromEntries(
      pages.map((page) => {
        const prefix = locale === "en" ? "" : "/" + locale
        return [page, page === "home" ? prefix || "/" : prefix + "/" + page]
      })
    ),
  ])
) as Record<Lang, Record<Page, string>>

export function contactEmail(configured: string | undefined) {
  return configured?.trim() || "hello@genesy.app"
}

type Env = Partial<Record<string, string>>

/** Where the footer sends people to shop or sign in; staging sets its own hosts. */
export function appLinks(env: Env) {
  return {
    flow: env.NEXT_PUBLIC_FLOW_URL || "https://flow.genesy.app",
    shop: env.NEXT_PUBLIC_SHOP_URL || "https://shop.genesy.app",
    office: env.NEXT_PUBLIC_OFFICE_URL || "https://office.genesy.app",
    field: env.NEXT_PUBLIC_FIELD_URL || "https://app.ruahaenergy.com",
    till: env.NEXT_PUBLIC_TILL_URL || "https://till.genesy.app",
  }
}

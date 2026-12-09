"use server"

import { listShippingOptions } from "@/lib/storefront"

/** Checkout asks this when the buyer picks a country: the API's delivery speeds for it. */
export async function shippingOptions(country: string) {
  return listShippingOptions(String(country).toUpperCase())
}

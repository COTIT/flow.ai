"use client"

import * as React from "react"
import { useLocale, useTranslations } from "next-intl"

import { Button } from "@verzo/ui/components/button"
import { Input } from "@verzo/ui/components/input"
import { Label } from "@verzo/ui/components/label"
import { Notice } from "@verzo/ui/components/notice"
import { Skeleton } from "@verzo/ui/components/skeleton"
import { formatMoney } from "@verzo/ui/lib/money"
import { cn } from "@verzo/ui/lib/utils"

import { placeOrder, type CheckoutState } from "@/app/actions"
import { shippingOptions } from "@/app/shipping-actions"
import type { ShippingOptionsResult } from "@/lib/storefront"
import { card, cardTitle, honey } from "@/lib/look"
import { useCart } from "@/lib/use-cart"

import { EmptyCart } from "./cart-view"

type Field = readonly [name: string, type: string, autoComplete: string]
const CONTACT: Field[] = [
  ["email", "email", "email"],
  ["phone", "tel", "tel"],
  ["name", "text", "name"],
]
const ADDRESS: Field[] = [
  ["line1", "text", "address-line1"],
  ["line2", "text", "address-line2"],
]
const PLACE: Field[] = [
  ["postal_code", "text", "postal-code"],
  ["city", "text", "address-level2"],
  ["country", "text", "country"],
]
const FIELDS = [...CONTACT, ...ADDRESS, ...PLACE]
/** Under its field, as drawn: only the email has a hint. */
const HINTED = new Set(["email"])

const thumb = cn(honey, "size-12 shrink-0 rounded-[12px]")

/** Mock `ShopCheckout`: Contact and Shipping address cards beside "Your order". */
export function CheckoutForm({
  countries,
}: {
  countries: { code: string; name: string }[]
}) {
  const t = useTranslations("checkout")
  const locale = useLocale()
  const { lines, ready } = useCart()
  const formRef = React.useRef<HTMLFormElement>(null)
  // React resets uncontrolled fields after a server action, including validation failures.
  const [values, setValues] = React.useState<Record<string, string>>({})
  // One key per visit: a double submit or a retry places one order, not two.
  const [key] = React.useState(() => crypto.randomUUID())
  // The API's delivery speeds for the chosen country; `key` says which pick they answer.
  const [attempt, setAttempt] = React.useState(0)
  const [speeds, setSpeeds] = React.useState<{
    key: string
    result: ShippingOptionsResult
  } | null>(null)
  const [method, setMethod] = React.useState("")
  // Only a country from the list has speeds; a tampered one is the server's to refuse.
  const country = countries.some((c) => c.code === values.country)
    ? values.country!
    : ""
  const speedsKey = `${country}:${attempt}`
  React.useEffect(() => {
    if (!country) return
    let live = true // a slower reply for an earlier country never wins
    shippingOptions(country).then(
      (result) => live && setSpeeds({ key: speedsKey, result }),
      () => live && setSpeeds({ key: speedsKey, result: { ok: false } })
    )
    return () => {
      live = false
    }
  }, [country, speedsKey])
  const [state, action, pending] = React.useActionState<
    CheckoutState,
    FormData
  >(placeOrder, {})

  React.useEffect(() => {
    formRef.current
      ?.querySelector<HTMLElement>('[aria-invalid="true"]')
      ?.focus()
  }, [state])

  if (ready && !lines.length) return <EmptyCart />

  // The API's 422 paths: customer fields go under their input, the rest (e.g.
  // `lines.1.quantity`, named by the cart line's product) into the notice on top.
  const fieldMessages: Record<string, string[]> = {}
  const orderMessages: string[] = []
  for (const [path, messages] of Object.entries(state.errors ?? {})) {
    if (path === "shipment_method_id") continue
    const field = /^customer\.(?:shipping_address\.)?(\w+)$/.exec(path)?.[1]
    if (field && FIELDS.some(([name]) => name === field))
      fieldMessages[field] = messages
    else {
      const line = /^lines\.(\d+)\./.exec(path)?.[1]
      const name = line ? lines[Number(line)]?.name : null
      orderMessages.push(...messages.map((m) => (name ? `${name}: ${m}` : m)))
    }
  }
  const speedMessages = state.missing?.includes("shipment_method")
    ? [t("delivery.required")]
    : state.errors?.shipment_method_id && [
        t("invalid"),
        ...state.errors.shipment_method_id,
      ]
  const fieldsWrong =
    Object.keys(fieldMessages).length > 0 ||
    (state.missing?.length ?? 0) > 0 ||
    Boolean(speedMessages)

  const loaded = country && speeds?.key === speedsKey ? speeds.result : null
  const options = loaded?.ok ? loaded.options : []
  // One speed only: nothing to choose, so it is chosen.
  const chosen =
    options.find((o) => o.shipment_method_id === method) ??
    (options.length === 1 ? options[0] : undefined)
  const noShipping = loaded?.ok === true && !options.length
  const countryName = countries.find((c) => c.code === country)?.name ?? country

  const field = ([name, type, autoComplete]: Field, className?: string) => {
    const missing = state.missing?.includes(name)
    // The API's text is English only: a translated line first, its words after as the detail.
    const messages =
      name === "country" && (missing || fieldMessages[name])
        ? [t("invalidCountry")]
        : missing
          ? [t("required")]
          : fieldMessages[name] && [t("invalid"), ...fieldMessages[name]]
    // The error first: it is what the buyer must act on.
    const described = [
      messages && `${name}-error`,
      HINTED.has(name) && `${name}-hint`,
    ]
      .filter(Boolean)
      .join(" ")
    return (
      <div
        key={name}
        className={cn("flex min-w-0 flex-col gap-1.5", className)}
      >
        <Label htmlFor={name} className="text-[13px]">
          {t(`field.${name}`)}
        </Label>
        {name === "country" ? (
          <select
            id={name}
            name={name}
            autoComplete={autoComplete}
            value={values[name] ?? ""}
            onChange={(event) => {
              // Speeds and prices are per country: the old pick may not exist here.
              setMethod("")
              setValues((current) => ({
                ...current,
                [name]: event.target.value,
              }))
            }}
            required
            aria-invalid={messages ? true : undefined}
            aria-describedby={described || undefined}
            data-slot="input"
            className="h-11 w-full min-w-0 rounded-lg border border-input bg-background px-2.5 text-base outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 aria-invalid:border-destructive md:text-sm"
          >
            <option value="">{t("selectCountry")}</option>
            {countries.map(({ code, name }) => (
              <option key={code} value={code}>
                {name}
              </option>
            ))}
          </select>
        ) : (
          <Input
            id={name}
            name={name}
            type={type}
            autoComplete={autoComplete}
            maxLength={name === "phone" ? 50 : 255}
            required={name !== "phone" && name !== "line2"}
            value={values[name] ?? ""}
            onChange={(event) =>
              setValues((current) => ({
                ...current,
                [name]: event.target.value,
              }))
            }
            aria-invalid={messages ? true : undefined}
            aria-describedby={described || undefined}
          />
        )}
        {HINTED.has(name) ? (
          <p id={`${name}-hint`} className="text-xs text-muted-foreground">
            {t(`hint.${name}`)}
          </p>
        ) : null}
        {messages ? (
          <p
            id={`${name}-error`}
            aria-live="polite"
            className="text-xs font-medium text-(--tone-error)"
          >
            {messages.join(" ")}
          </p>
        ) : null}
      </div>
    )
  }

  return (
    <form
      ref={formRef}
      action={action}
      // Failed actions keep native controls intact; successful checkout redirects away.
      onReset={(event) => event.preventDefault()}
      className="grid grid-cols-12 gap-3 md:gap-4"
      noValidate
    >
      <input type="hidden" name="key" value={key} />
      <input
        type="hidden"
        name="lines"
        value={JSON.stringify(
          lines.map(({ productId, variantId, quantity }) => ({
            productId,
            variantId,
            quantity,
          }))
        )}
      />
      <div className="col-span-12 flex min-w-0 flex-col gap-4 md:col-span-8">
        {state.problem ? (
          <Notice
            // Too busy is temporary and not the buyer's fault: a warning, not an error.
            variant={state.problem === "busy" ? "warning" : "error"}
            title={t(`problem.${state.problem}`)}
          />
        ) : orderMessages.length ? (
          <Notice variant="error" title={t("orderTitle")}>
            <ul className="list-inside list-disc">
              {orderMessages.map((m) => (
                <li key={m}>{m}</li>
              ))}
            </ul>
          </Notice>
        ) : fieldsWrong ? (
          <Notice variant="error" title={t("fieldsTitle")} />
        ) : null}
        <section aria-labelledby="checkout-contact" className={card}>
          <h2 id="checkout-contact" className={cardTitle}>
            {t("contact")}
          </h2>
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
            {CONTACT.map((f) =>
              field(f, f[0] === "name" ? "md:col-span-2" : undefined)
            )}
          </div>
        </section>
        <section aria-labelledby="checkout-address" className={card}>
          <h2 id="checkout-address" className={cardTitle}>
            {t("address")}
          </h2>
          {ADDRESS.map((f) => field(f))}
          <div className="grid grid-cols-2 gap-4 md:grid-cols-3">
            {PLACE.map((f) =>
              field(
                f,
                f[0] === "country" ? "col-span-2 md:col-span-1" : undefined
              )
            )}
          </div>
        </section>
        <fieldset
          aria-describedby={speedMessages ? "shipment_method-error" : undefined}
          aria-busy={country && !loaded ? true : undefined}
          className={cn(card, "min-w-0")}
        >
          <legend className={cn(cardTitle, "float-left w-full")}>
            {t("delivery.title")}
          </legend>
          {!country ? (
            <p className="text-[13px] text-muted-foreground">
              {t("delivery.pickCountry")}
            </p>
          ) : !loaded ? (
            <div aria-hidden className="flex flex-col gap-2">
              <Skeleton className="h-14 w-full rounded-[12px]" />
              <Skeleton className="h-14 w-full rounded-[12px]" />
            </div>
          ) : !loaded.ok ? (
            <Notice
              variant="error"
              title={t("delivery.unavailable")}
              action={
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => setAttempt((n) => n + 1)}
                >
                  {t("delivery.retry")}
                </Button>
              }
            />
          ) : noShipping ? (
            <Notice
              variant="warning"
              title={t("delivery.none", { country: countryName })}
            >
              {t("delivery.noneBody")}
            </Notice>
          ) : (
            <div className="flex flex-col gap-2">
              {options.map((o) => (
                <label
                  key={o.shipment_method_id}
                  className="flex min-h-14 cursor-pointer items-center gap-3 rounded-[12px] border border-(--hair-2) px-4 py-3 has-checked:border-primary has-checked:bg-(--tint-success) has-focus-visible:ring-3 has-focus-visible:ring-ring/50"
                >
                  <input
                    type="radio"
                    name="shipment_method"
                    value={o.shipment_method_id}
                    checked={
                      chosen?.shipment_method_id === o.shipment_method_id
                    }
                    onChange={() => setMethod(o.shipment_method_id)}
                    required
                    aria-invalid={speedMessages ? true : undefined}
                    className="size-4 shrink-0 accent-(--color-primary)"
                  />
                  <span className="flex min-w-0 flex-auto flex-col">
                    <span className="text-[13px] font-semibold">{o.name}</span>
                    {o.lead_time_hours !== null ? (
                      <span className="text-xs text-muted-foreground">
                        {t("delivery.days", {
                          // Display only: the API promises hours, the buyer reads days.
                          days: Math.max(1, Math.ceil(o.lead_time_hours / 24)),
                        })}
                      </span>
                    ) : null}
                  </span>
                  <span className="text-[13px] font-semibold tabular-nums">
                    {t("delivery.price", {
                      price: formatMoney(
                        o.price_net,
                        o.decimals,
                        o.currency,
                        locale
                      ),
                    })}
                  </span>
                </label>
              ))}
            </div>
          )}
          {speedMessages ? (
            <p
              id="shipment_method-error"
              aria-live="polite"
              className="text-xs font-medium text-(--tone-error)"
            >
              {speedMessages.join(" ")}
            </p>
          ) : null}
        </fieldset>
      </div>

      <section
        aria-labelledby="checkout-order"
        className={cn(card, "afm-summary col-span-12 md:col-span-4")}
      >
        <h2 id="checkout-order" className={cardTitle}>
          {t("summary")}
        </h2>
        {ready ? (
          <ul className="flex flex-col gap-3">
            {lines.map((l) => (
              <li
                key={`${l.productId}:${l.variantId}`}
                className="flex items-center gap-3"
              >
                <span aria-hidden className={thumb} />
                <div className="min-w-0 flex-auto">
                  <p className="text-[13px] font-semibold">
                    {l.name}
                    {l.variantLabel ? ` · ${l.variantLabel}` : ""}
                  </p>
                  <p className="text-xs text-muted-foreground tabular-nums">
                    {l.quantity} ×{" "}
                    {formatMoney(l.priceGross, l.decimals, l.currency, locale)}
                  </p>
                </div>
              </li>
            ))}
          </ul>
        ) : (
          <div aria-hidden className="flex items-center gap-3">
            <Skeleton className={thumb} />
            <div className="flex flex-auto flex-col gap-2">
              <Skeleton className="h-3.5 w-3/4" />
              <Skeleton className="h-3 w-1/3" />
            </div>
          </div>
        )}
        <div className="h-px bg-(--hair)" />
        {chosen ? (
          <p className="flex justify-between gap-3 text-[13px]">
            <span>{t("delivery.line", { name: chosen.name })}</span>
            <span className="font-semibold tabular-nums">
              {t("delivery.price", {
                price: formatMoney(
                  chosen.price_net,
                  chosen.decimals,
                  chosen.currency,
                  locale
                ),
              })}
            </span>
          </p>
        ) : null}
        <p className="text-xs text-muted-foreground">{t("totalNext")}</p>
        <Button
          type="submit"
          disabled={
            !ready || pending || noShipping || Boolean(country && !loaded)
          }
          size="lg"
          className="w-full"
        >
          {t("place")}
        </Button>
      </section>
    </form>
  )
}

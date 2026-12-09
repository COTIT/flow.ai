"use client"

import * as React from "react"
import { useFormatter, useTranslations } from "next-intl"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { useSession } from "@verzo/api-client/auth"
import {
  settingsGet,
  settingsUpdate,
} from "@verzo/api-client/endpoints/settings"
import {
  getShipmentMethodsListQueryKey,
  useShipmentMethodsCreate,
  useShipmentMethodsDelete,
  useShipmentMethodsList,
  useShipmentMethodsUpdate,
} from "@verzo/api-client/endpoints/shipment-methods"
import { useWarehousesList } from "@verzo/api-client/endpoints/warehouses"
import type {
  SettingsMeta,
  ShipmentMethodResource,
} from "@verzo/api-client/model"
import { ApiError, fieldErrors } from "@verzo/ui/components/api-error"
import { Button } from "@verzo/ui/components/button"
import { EmptyState } from "@verzo/ui/components/empty-state"
import { Input } from "@verzo/ui/components/input"
import { Notice } from "@verzo/ui/components/notice"
import { Tile } from "@/components/bento"
import { Field, selectClass } from "@/components/field"
import { PageHead } from "@/components/list"
import { Done, LoadError, NoAccess, useDone } from "@/components/states"
import { useRights } from "@/lib/can"
import { allWarehouses } from "@/lib/warehouses"

type Parcel = Partial<Record<"weight" | "length" | "width" | "height", string>>
type ShippingSettings = Record<string, unknown> & {
  rule?: "cheapest" | "fastest"
  ship_from_warehouse_id?: string | null
  default_parcel?: Parcel | null
  easypost?: { api_key?: string | null; webhook_secret?: string | null }
}
type Integrations = Record<string, unknown> & { shipping?: ShippingSettings }
// shortcut: webhook health is read from `meta.shipping` if the API sends it (A2/A4 decide the shape).
type Health = {
  webhook_registered?: boolean
  last_webhook_at?: string | null
  webhook_disabled_at?: string | null
}
type SettingsResponse = { data: unknown; meta?: SettingsMeta & { shipping?: Health } }
const PARCEL = ["weight", "length", "width", "height"] as const

export default function ShippingSettingsPage() {
  const workspace = useSession((s) => s.workspaceId)
  const token = useSession((s) => s.token)
  const rights = useRights()
  if (!workspace || !token || !rights.read) return null
  if (!rights.may("workspace_admin")) return <NoAccess />
  return <ShippingSettings key={`${workspace}:${token}`} workspace={workspace} />
}

function ShippingSettings({ workspace }: { workspace: string }) {
  const t = useTranslations()
  const format = useFormatter()
  const queryClient = useQueryClient()
  const done = useDone()
  const queryKey = ["shipping-settings", workspace]
  const settings = useQuery<SettingsResponse>({
    queryKey,
    queryFn: ({ signal }) =>
      settingsGet(workspace, { type: "integrations" }, undefined, signal),
    retry: false,
  })
  const warehouses = useWarehousesList(workspace, allWarehouses)
  const save = useMutation({
    mutationFn: (integrations: Integrations) =>
      settingsUpdate(workspace, { integrations }),
    onMutate: done.clear,
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey })
      done.show(t("shipping.settings.saved"))
    },
  })
  const integrations = (settings.data?.data ?? {}) as Integrations
  const shipping = integrations.shipping ?? {}
  const health = settings.data?.meta?.shipping
  const errors = fieldErrors(save.error)
  const ago = (iso: string) => format.relativeTime(new Date(iso))

  return (
    <>
      <PageHead
        eyebrow={t("shell.settings")}
        title={t("shipping.settings.title")}
        description={t("shipping.settings.intro")}
      />
      <Done message={done.message} />
      {settings.isPending ? (
        <p role="status">{t("common.loading")}</p>
      ) : settings.isError ? (
        <LoadError
          error={settings.error}
          onRetry={() => void settings.refetch()}
        />
      ) : (
        <form
          key={settings.dataUpdatedAt}
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.preventDefault()
            const form = new FormData(event.currentTarget)
            const text = (k: string) => String(form.get(k) ?? "").trim()
            const parcel: Parcel = {}
            for (const k of PARCEL) parcel[k] = text(`parcel.${k}`)
            save.mutate({
              ...integrations,
              shipping: {
                ...shipping,
                rule: text("rule") === "fastest" ? "fastest" : "cheapest",
                ship_from_warehouse_id: text("warehouse") || null,
                // Typed as written: the API converts and checks the numbers.
                default_parcel: parcel,
                easypost: {
                  ...shipping.easypost,
                  api_key: String(form.get("api_key") ?? "") || null,
                },
              },
            })
          }}
        >
          <Tile id="shipping-easypost" title="EasyPost" span="col-span-12">
            <Field
              id="easypost-key"
              label={t("shipping.settings.apiKey")}
              errors={errors["integrations.shipping.easypost.api_key"]}
            >
              <Input
                name="api_key"
                type="password"
                autoComplete="new-password"
                defaultValue={shipping.easypost?.api_key ?? ""}
                maxLength={2048}
              />
            </Field>
            <p className="text-sm text-muted-foreground">
              {t("shipping.settings.maskHint")}
            </p>
            {!shipping.easypost?.api_key ? (
              <Notice variant="info" title={t("shipping.settings.noKey")} />
            ) : health?.webhook_disabled_at ? (
              <Notice
                variant="warning"
                title={t("shipping.settings.webhookDisabled", {
                  ago: ago(health.webhook_disabled_at),
                })}
              />
            ) : health?.last_webhook_at ? (
              <Notice
                variant="success"
                title={t("shipping.settings.webhookOk", {
                  ago: ago(health.last_webhook_at),
                })}
              />
            ) : health ? (
              <Notice
                variant="info"
                title={t(
                  health.webhook_registered
                    ? "shipping.settings.webhookWaiting"
                    : "shipping.settings.webhookPending"
                )}
              />
            ) : null}
          </Tile>
          <Tile
            id="shipping-defaults"
            title={t("shipping.settings.defaults")}
            span="col-span-12"
          >
            <div className="grid gap-4 md:grid-cols-2">
              <Field
                id="ship-from"
                label={t("shipping.settings.warehouse")}
                errors={errors["integrations.shipping.ship_from_warehouse_id"]}
              >
                <select
                  name="warehouse"
                  className={selectClass}
                  defaultValue={shipping.ship_from_warehouse_id ?? ""}
                >
                  <option value="">{t("shipping.settings.noWarehouse")}</option>
                  {warehouses.data?.data.map((w) => (
                    <option key={w.id} value={w.id}>
                      {w.name}
                    </option>
                  ))}
                </select>
              </Field>
              <Field id="ship-rule" label={t("shipping.settings.rule")}>
                <select
                  name="rule"
                  className={selectClass}
                  defaultValue={shipping.rule ?? "cheapest"}
                >
                  <option value="cheapest">{t("shipping.settings.cheapest")}</option>
                  <option value="fastest">{t("shipping.settings.fastest")}</option>
                </select>
              </Field>
            </div>
            <fieldset className="flex flex-col gap-2">
              <legend className="mb-2 text-sm font-medium">
                {t("shipping.settings.box")}
              </legend>
              <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
                {PARCEL.map((k) => (
                  <Field
                    key={k}
                    id={`parcel-${k}`}
                    label={t(`shipping.settings.${k}`)}
                    errors={errors[`integrations.shipping.default_parcel.${k}`]}
                  >
                    <Input
                      name={`parcel.${k}`}
                      inputMode="decimal"
                      defaultValue={shipping.default_parcel?.[k] ?? ""}
                    />
                  </Field>
                ))}
              </div>
              <p className="text-sm text-muted-foreground">
                {t("shipping.settings.boxHint")}
              </p>
            </fieldset>
          </Tile>
          <ApiError error={save.error} fallback={t("common.error")} />
          <Button
            type="submit"
            className="self-start"
            disabled={save.isPending || settings.isFetching}
          >
            {t("invoices.save")}
          </Button>
        </form>
      )}
      <Speeds workspace={workspace} />
    </>
  )
}

/** Standard / Express: the speeds the shop offers, each with a price and lead time per country. */
function Speeds({ workspace }: { workspace: string }) {
  const t = useTranslations()
  const queryClient = useQueryClient()
  const done = useDone()
  const list = useShipmentMethodsList(workspace, { page_size: 100 })
  const changed = (message: string) => () => {
    done.show(message)
    void queryClient.invalidateQueries({
      queryKey: getShipmentMethodsListQueryKey(workspace),
    })
  }
  const create = useShipmentMethodsCreate({
    mutation: { onMutate: done.clear, onSuccess: changed(t("shipping.settings.speedSaved")) },
  })
  const update = useShipmentMethodsUpdate({
    mutation: { onMutate: done.clear, onSuccess: changed(t("shipping.settings.speedSaved")) },
  })
  const remove = useShipmentMethodsDelete({
    mutation: { onMutate: done.clear, onSuccess: changed(t("shipping.settings.speedRemoved")) },
  })
  const rows = (m: ShipmentMethodResource) =>
    (m.countries ?? []) as { country?: string; price?: string; lead_time_hours?: number }[]

  return (
    <Tile
      id="shipping-speeds"
      title={t("shipping.settings.speeds")}
      span="col-span-12"
    >
      <p className="text-sm text-muted-foreground">
        {t("shipping.settings.speedsIntro")}
      </p>
      <Done message={done.message} />
      {list.isPending ? (
        <p role="status">{t("common.loading")}</p>
      ) : list.isError ? (
        <LoadError error={list.error} onRetry={() => void list.refetch()} />
      ) : list.data.data.length === 0 ? (
        <EmptyState
          title={t("shipping.settings.noSpeeds")}
          description={t("shipping.settings.noSpeedsText")}
        />
      ) : (
        <ul className="flex flex-col gap-3">
          {list.data.data.map((m) => (
            <li
              key={m.id}
              data-testid="shipping-speed"
              className="flex flex-col gap-2 rounded-[12px] border border-(--hair) p-4"
            >
              <div className="flex items-center justify-between gap-3">
                <span className="font-semibold">{m.name}</span>
                <Button
                  variant="outline"
                  size="sm"
                  className="text-(--tone-error)"
                  disabled={remove.isPending}
                  onClick={() => remove.mutate({ workspace, shipmentMethod: m.id })}
                >
                  {t("shipping.settings.remove")}
                </Button>
              </div>
              {rows(m).length ? (
                <ul className="flex flex-col gap-1 text-[13px]">
                  {rows(m).map((r, i) => (
                    <li key={i} className="flex justify-between gap-3">
                      <span>{r.country}</span>
                      <span className="tabular-nums">
                        {t("shipping.settings.priceLead", {
                          price: r.price ?? "",
                          hours: r.lead_time_hours ?? 0,
                        })}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : null}
              <CountryForm
                id={m.id}
                pending={update.isPending}
                onAdd={(row) =>
                  update.mutate({
                    workspace,
                    shipmentMethod: m.id,
                    data: {
                      countries: [...rows(m), row],
                      price_impact_business: m.price_impact_business,
                      price_impact_consumer: m.price_impact_consumer,
                    },
                  })
                }
              />
            </li>
          ))}
        </ul>
      )}
      <form
        className="flex flex-wrap items-end gap-3"
        onSubmit={(e) => {
          e.preventDefault()
          const f = new FormData(e.currentTarget)
          create.mutate({
            workspace,
            data: {
              name: String(f.get("name") ?? "").trim(),
              // shortcut: Sayla picks the carrier per parcel, so the speed has no carrier and no
              // weight band of its own; revisit if speeds ever split by weight.
              carrier: "EasyPost",
              min_weight: "0",
              max_weight: "1000000",
              shipping_costs: "0",
              can_be_selected: true,
            },
          })
        }}
      >
        <Field
          id="speed-name"
          label={t("shipping.settings.newSpeed")}
          errors={fieldErrors(create.error).name}
        >
          <select name="name" className={selectClass} defaultValue="Standard">
            <option value="Standard">{t("shipping.settings.standard")}</option>
            <option value="Express">{t("shipping.settings.express")}</option>
          </select>
        </Field>
        <Button type="submit" variant="outline" disabled={create.isPending}>
          {t("shipping.settings.add")}
        </Button>
      </form>
      <ApiError
        error={create.error ?? update.error ?? remove.error}
        fallback={t("common.error")}
      />
    </Tile>
  )
}

function CountryForm({
  id,
  pending,
  onAdd,
}: {
  id: string
  pending: boolean
  onAdd: (row: { country: string; price: string; lead_time_hours: number }) => void
}) {
  const t = useTranslations()
  return (
    <form
      className="grid grid-cols-2 items-end gap-3 md:grid-cols-4"
      onSubmit={(e) => {
        e.preventDefault()
        const f = new FormData(e.currentTarget)
        onAdd({
          country: String(f.get("country") ?? "").trim().toUpperCase(),
          price: String(f.get("price") ?? "").trim(),
          lead_time_hours: Number(f.get("hours") ?? 0),
        })
        e.currentTarget.reset()
      }}
    >
      <Field id={`${id}-country`} label={t("shipping.settings.country")}>
        <Input name="country" maxLength={2} required autoComplete="off" />
      </Field>
      <Field id={`${id}-price`} label={t("shipping.settings.price")}>
        <Input name="price" inputMode="decimal" required />
      </Field>
      <Field id={`${id}-hours`} label={t("shipping.settings.leadTime")}>
        <Input name="hours" type="number" min={0} inputMode="numeric" required />
      </Field>
      <Button type="submit" variant="outline" disabled={pending}>
        {t("shipping.settings.addCountry")}
      </Button>
    </form>
  )
}

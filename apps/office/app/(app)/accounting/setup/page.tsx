"use client"

import * as React from "react"
import { useQueryClient } from "@tanstack/react-query"
import { useLocale, useTranslations } from "next-intl"

import { useSession } from "@verzo/api-client/auth"
import {
  getAccountingSetupGetQueryKey,
  useAccountingAccountsList,
  useAccountingSetupGet,
  useAccountingSetupUpdate,
} from "@verzo/api-client/endpoints/accounting"
import type { SetupResource } from "@verzo/api-client/model"
import { ApiError, fieldErrors } from "@verzo/ui/components/api-error"
import { Button } from "@verzo/ui/components/button"
import { Card } from "@verzo/ui/components/card"
import { Notice } from "@verzo/ui/components/notice"
import { formatDateTime } from "@verzo/ui/lib/format"
import { DetailSkeleton } from "@/components/bento"
import { Field, selectClass } from "@/components/field"
import { PageHead } from "@/components/list"
import {
  AccountPicker,
  CurrencyPicker,
  accountLabel,
} from "@/components/pickers"
import { StatusBadge } from "@/components/status-badge"
import { Done, LoadError, useDone } from "@/components/states"
import { Freshness } from "@/components/freshness"
import { useCan } from "@/lib/can"
import { useIdempotencyKey } from "@/lib/idempotency"

import { AccountingTabs, isStale, roles, useReasons, useWord } from "../shared"

/** The book's setup (Form card): currency, timezone, role → account. Read-only once active. */
export default function SetupPage() {
  const t = useTranslations()
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const setup = useAccountingSetupGet(workspaceId, {
    query: { enabled: Boolean(workspaceId) },
  })
  // Kept here: the form remounts on each saved version, its outcome must survive that.
  const done = useDone()
  return (
    <>
      <PageHead
        actions={<Freshness query={setup} />}
        eyebrow={t("shell.accounting")}
        title={t("accounting.setup.title")}
        tabs={<AccountingTabs />}
      />
      {setup.isPending ? (
        <DetailSkeleton />
      ) : setup.isError ? (
        <LoadError error={setup.error} onRetry={() => void setup.refetch()} />
      ) : (
        // Remount on a new version so the form starts from the saved values.
        <SetupForm
          key={setup.data.data.version}
          setup={setup.data.data}
          done={done}
        />
      )}
    </>
  )
}

function SetupForm({
  setup,
  done,
}: {
  setup: SetupResource
  done: ReturnType<typeof useDone>
}) {
  const t = useTranslations()
  const locale = useLocale()
  const word = useWord()
  const reasons = useReasons()
  const queryClient = useQueryClient()
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const mayConfigure = useCan("accounting.configure")
  const editable = mayConfigure && setup.allowed_actions.includes("update")
  const enabled = { query: { enabled: Boolean(workspaceId) } }
  // One page of accounts names the mapped roles; a mapped account beyond it is read alone.
  const accounts = useAccountingAccountsList(
    workspaceId,
    { page_size: "100" },
    enabled
  )
  const [currency, setCurrency] = React.useState(
    setup.functional_currency?.id ?? ""
  )
  const [mapped, setMapped] = React.useState<Record<string, string>>(() => ({
    ...(setup.account_mappings as Record<string, string>),
  }))
  const key = useIdempotencyKey()
  const refresh = () =>
    void queryClient.invalidateQueries({
      queryKey: getAccountingSetupGetQueryKey(workspaceId),
    })
  const save = useAccountingSetupUpdate({
    mutation: {
      onSuccess: () => {
        done.show(t("done.accounting.setupSaved"))
        refresh()
      },
      onError: (e) => {
        if (isStale(e)) refresh()
      },
      onSettled: (_d, e) => key.settle(e),
    },
    request: key.request,
  })
  const errors = fieldErrors(save.error)
  const zones = React.useMemo(() => {
    const all = Intl.supportedValuesOf("timeZone")
    return setup.timezone && !all.includes(setup.timezone)
      ? [setup.timezone, ...all]
      : all
  }, [setup.timezone])
  const named = (id: string) => {
    const a = accounts.data?.data.find((x) => x.id === id)
    return a ? accountLabel(a) : undefined
  }

  return (
    <form
      className="flex flex-col gap-5"
      onSubmit={(e) => {
        e.preventDefault()
        done.clear()
        const f = new FormData(e.currentTarget)
        const text = (k: string) => String(f.get(k) ?? "")
        const account_mappings = Object.fromEntries(
          roles.map((r) => [r, text(`role.${r}`)]).filter(([, id]) => id)
        )
        save.mutate({
          workspace: workspaceId,
          data: {
            client_ref: key.request.headers["Idempotency-Key"],
            expected_version: setup.version,
            payload: {
              functional_currency_id:
                text("functional_currency_id") || undefined,
              timezone: text("timezone") || undefined,
              account_mappings,
            },
          },
        })
      }}
    >
      <Done message={done.message} />
      {setup.state === "active" ? (
        <Notice
          variant="info"
          title={t("accounting.setup.activeInfo", {
            at: setup.activated_at
              ? formatDateTime(setup.activated_at, locale)
              : "",
          })}
        />
      ) : (
        <Notice variant="info" title={t("accounting.setup.setupInfo")} />
      )}
      {!editable && setup.state !== "active" ? (
        <Notice variant="info" title={t("accounting.setup.readOnly")} />
      ) : null}
      {setup.missing_roles.length ? (
        <Notice
          variant="warning"
          title={t("accounting.setup.missing", {
            count: setup.missing_roles.length,
          })}
        >
          {setup.missing_roles.map((r) => word("roles", r)).join(", ")}
        </Notice>
      ) : setup.configured ? (
        <Notice
          variant="success"
          live={false}
          title={t("accounting.setup.configured")}
        />
      ) : null}

      <Card className="gap-4 px-6 py-6 max-md:p-4">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-xs font-bold tracking-[0.08em] text-muted-foreground uppercase">
            {t("accounting.setup.book")}
          </h2>
          <StatusBadge
            status={setup.state}
            label={word("bookStates", setup.state)}
            tone={setup.state === "active" ? "teal" : "gold"}
          />
        </div>
        <fieldset disabled={!editable} className="grid gap-4 md:grid-cols-2">
          <Field
            id="setup-currency"
            label={t("accounting.setup.currency")}
            errors={errors["payload.functional_currency_id"]}
          >
            <CurrencyPicker
              name="functional_currency_id"
              value={currency}
              onChange={setCurrency}
              knownLabel={
                currency && currency === setup.functional_currency?.id
                  ? setup.functional_currency.code
                  : undefined
              }
              placeholder={t("accounting.setup.chooseCurrency")}
            />
          </Field>
          <Field
            id="setup-timezone"
            label={t("accounting.setup.timezone")}
            errors={errors["payload.timezone"]}
          >
            <select
              name="timezone"
              className={selectClass}
              defaultValue={setup.timezone ?? ""}
            >
              <option value="">{t("accounting.setup.chooseTimezone")}</option>
              {zones.map((z) => (
                <option key={z} value={z}>
                  {z}
                </option>
              ))}
            </select>
          </Field>
        </fieldset>
      </Card>

      <Card
        className="gap-4 px-6 py-6 max-md:p-4"
        role="region"
        aria-labelledby="setup-roles"
      >
        <h2
          id="setup-roles"
          className="text-xs font-bold tracking-[0.08em] text-muted-foreground uppercase"
        >
          {t("accounting.setup.roles")}
        </h2>
        <p className="text-[13px] text-muted-foreground">
          {t("accounting.setup.rolesHint")}
        </p>
        {errors["payload.account_mappings"]?.length ? (
          <p className="text-sm text-destructive">
            {errors["payload.account_mappings"].join(" ")}
          </p>
        ) : null}
        <fieldset disabled={!editable} className="grid gap-4 md:grid-cols-2">
          {roles.map((r) => (
            <Field
              key={r}
              id={`setup-role-${r}`}
              label={word("roles", r)}
              errors={errors[`payload.account_mappings.${r}`]}
            >
              <AccountPicker
                name={`role.${r}`}
                value={mapped[r] ?? ""}
                onChange={(id) => setMapped((m) => ({ ...m, [r]: id }))}
                filter={(a) => a.active}
                knownLabel={mapped[r] ? named(mapped[r]) : undefined}
                placeholder={t("accounting.setup.unmapped")}
              />
            </Field>
          ))}
        </fieldset>
      </Card>

      <ApiError
        error={save.error}
        fallback={t("common.error")}
        codes={reasons}
      />
      {editable ? (
        <Button
          type="submit"
          size="lg"
          className="self-end max-md:w-full"
          disabled={save.isPending}
        >
          {t("accounting.setup.save")}
        </Button>
      ) : null}
    </form>
  )
}

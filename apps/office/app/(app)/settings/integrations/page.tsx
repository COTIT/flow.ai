"use client"

import * as React from "react"
import Link from "next/link"
import { useFormatter, useTranslations } from "next-intl"
import { Plus } from "lucide-react"

import { useSession } from "@verzo/api-client/auth"
import {
  useIntegrationList,
  useIntegrationWrite,
} from "@verzo/api-client/business-approvals"
import {
  integrationsConnectionsCreate,
  integrationsConnectionsDisconnect,
  integrationsConnectionsTest,
  integrationsConnectionsUpdate,
  integrationsPairsActivate,
  integrationsJoinRulesSave,
  integrationsTolerancesUpdate,
  useIntegrationsJoinRulesGet,
  useIntegrationsTolerancesGet,
  integrationsPairsCreate,
  integrationsPairsPause,
} from "@verzo/api-client/endpoints/integrations"
import { fieldErrors } from "@verzo/ui/components/api-error"
import { Button } from "@verzo/ui/components/button"
import { ConfirmDialog } from "@verzo/ui/components/confirm-dialog"
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@verzo/ui/components/dialog"
import { EmptyState } from "@verzo/ui/components/empty-state"
import { Input } from "@verzo/ui/components/input"
import { Notice } from "@verzo/ui/components/notice"
import {
  errorText,
  label,
} from "@verzo/ui/components/business-approvals/labels"
import type {
  ConnectionView,
  PairView,
} from "@verzo/ui/components/business-approvals/types"
import { Field, selectClass } from "@/components/field"
import { CardState, ListCard, ListSkeleton, PageHead } from "@/components/list"
import { StatusBadge } from "@/components/status-badge"
import { Done, LoadError, useDone } from "@/components/states"
import { useCan } from "@/lib/can"

// The API keeps a stored secret when it gets this mask back (contracts.md §5.2, K18).
const MASK = "********"

// Sayla Office has no config or secret to edit: its connection is made by its own card (§15.7).
type Provider = Exclude<ConnectionView["provider"], "office">
const PROVIDERS: Provider[] = ["odoo", "netsuite", "zoho_inventory", "erpnext"]
// The one secret each provider stores, and its label (contracts §4.5, §12.1).
const SECRET = {
  odoo: ["api_key", "settings.apiKey"],
  netsuite: ["private_key", "settings.privateKey"],
  zoho_inventory: ["oauth_refresh", "settings.zohoSecret"],
  erpnext: ["api_secret", "settings.apiSecret"],
} as const
// Zoho data centres the API accepts (contracts §12.1) → message key.
const DATA_CENTRES = [
  ["com", "us"],
  ["eu", "eu"],
  ["in", "in"],
  ["com.au", "au"],
  ["ca", "ca"],
] as const

/** Odoo and NetSuite connections, and the workflows (pairs) between them. */
export default function IntegrationsPage() {
  const t = useTranslations("businessApprovals")
  const manage = useCan("integration.manage")
  const connections = useIntegrationList<ConnectionView>("connections")
  const pairs = useIntegrationList<PairView>("pairs")
  const write = useIntegrationWrite()
  const done = useDone()
  const [disconnecting, setDisconnecting] = React.useState<{
    c: ConnectionView
    open: boolean
  }>()
  const run = (call: (ws: string) => Promise<unknown>, message: string) => {
    done.clear()
    write.mutate(call, { onSuccess: () => done.show(t(message)) })
  }
  const byId = new Map((connections.data?.data ?? []).map((c) => [c.id, c]))
  // One per workspace, whatever its status (the API refuses a second).
  const office = connections.data?.data.find((c) => c.provider === "office")

  return (
    <>
      <PageHead
        title={t("settings.title")}
        description={t("settings.intro")}
        actions={
          manage ? (
            <ConnectionDialog
              onDone={() => done.show(t("settings.connectionAdded"))}
            />
          ) : null
        }
      />
      <Done message={done.message} />
      {write.error ? (
        <Notice variant="error" title={errorText(t, write.error)} />
      ) : null}

      <section
        aria-labelledby="sayla-office"
        className="flex flex-col gap-2 rounded-lg border p-4"
      >
        <h2 id="sayla-office" className="text-lg font-medium">
          {t("settings.office.title")}
        </h2>
        {connections.isSuccess ? (
          office ? (
            <p className="text-sm">
              {t(
                office.status === "disconnected"
                  ? "settings.office.disconnected"
                  : "settings.office.ready"
              )}
            </p>
          ) : (
            <>
              <p className="text-sm text-muted-foreground">
                {t("settings.office.text")}
              </p>
              {manage ? (
                <Button
                  className="self-start max-md:min-h-11"
                  disabled={write.isPending}
                  onClick={() =>
                    run(async (ws) => {
                      // Created as draft; the probe makes it active (§15.7).
                      const made = await integrationsConnectionsCreate(ws, {
                        provider: "office",
                        label: "Sayla Office",
                        config: {},
                      })
                      await integrationsConnectionsTest(
                        ws,
                        made.data.connection_id
                      )
                    }, "settings.office.done")
                  }
                >
                  {t("settings.office.use")}
                </Button>
              ) : null}
            </>
          )
        ) : null}
      </section>

      <h2 className="text-lg font-medium">{t("settings.connections")}</h2>
      <ListCard>
        {connections.isPending ? (
          <ListSkeleton columns={[{ label: "" }, { label: "" }]} />
        ) : connections.isError ? (
          <CardState>
            <LoadError
              error={connections.error}
              onRetry={() => void connections.refetch()}
            />
          </CardState>
        ) : connections.data.data.length === 0 ? (
          <CardState>
            <EmptyState
              title={t("settings.noConnections")}
              description={t("settings.noConnectionsText")}
            />
          </CardState>
        ) : (
          <ul className="divide-y">
            {connections.data.data.map((c) => (
              <li key={c.id} className="flex flex-col gap-2 p-4">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-medium">{c.label}</span>
                  <span className="text-sm text-muted-foreground">
                    {label(t, "provider", c.provider)}
                  </span>
                  <StatusBadge
                    status={c.status === "active" ? "active" : "pending"}
                    tone={
                      c.status === "active"
                        ? "teal"
                        : c.status === "draft"
                          ? "slate"
                          : c.status === "degraded"
                            ? "gold"
                            : "red"
                    }
                    label={label(t, "connectionStatus", c.status)}
                  />
                </div>
                {c.status_reason ? (
                  <p className="text-sm">
                    {label(t, "connectionReason", c.status_reason)}
                  </p>
                ) : null}
                <SecretLine c={c} />
                <Probe c={c} />
                {manage ? (
                  <div className="flex flex-wrap gap-2">
                    <Button
                      variant="outline"
                      className="max-md:min-h-11"
                      aria-label={`${t("settings.test")}: ${c.label}`}
                      disabled={write.isPending}
                      onClick={() =>
                        run(
                          (ws) => integrationsConnectionsTest(ws, c.id),
                          "settings.tested"
                        )
                      }
                    >
                      {t("settings.test")}
                    </Button>
                    {c.provider !== "office" ? (
                      <ConnectionDialog
                        connection={
                          c as ConnectionView & { provider: Provider }
                        }
                        onDone={() => done.show(t("settings.connectionSaved"))}
                      />
                    ) : null}
                    {c.status !== "disconnected" ? (
                      <Button
                        variant="outline"
                        className="max-md:min-h-11"
                        aria-label={`${t("settings.disconnect")}: ${c.label}`}
                        onClick={() => setDisconnecting({ c, open: true })}
                      >
                        {t("settings.disconnect")}
                      </Button>
                    ) : null}
                  </div>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </ListCard>

      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-lg font-medium">{t("settings.pairs")}</h2>
        {manage && connections.data?.data.length ? (
          <PairDialog
            connections={connections.data.data}
            onDone={() => done.show(t("settings.pairAdded"))}
          />
        ) : null}
      </div>
      <ListCard>
        {pairs.isPending ? (
          <ListSkeleton columns={[{ label: "" }, { label: "" }]} />
        ) : pairs.isError ? (
          <CardState>
            <LoadError
              error={pairs.error}
              onRetry={() => void pairs.refetch()}
            />
          </CardState>
        ) : pairs.data.data.length === 0 ? (
          <CardState>
            <EmptyState
              title={t("settings.noPairs")}
              description={t("settings.noPairsText")}
            />
          </CardState>
        ) : (
          <ul className="divide-y">
            {pairs.data.data.map((p) => {
              // A single-system (Zoho) pair names its one connection (contracts §12.8).
              const single = p.source_connection_id === p.target_connection_id
              const name = single
                ? (byId.get(p.source_connection_id)?.label ?? "Zoho")
                : t("settings.pairName", {
                    source: byId.get(p.source_connection_id)?.label ?? "Odoo",
                    target:
                      byId.get(p.target_connection_id)?.label ?? "NetSuite",
                  })
              return (
                <li key={p.id} className="flex flex-col gap-2 p-4">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-medium">{name}</span>
                    <span className="text-sm text-muted-foreground">
                      {single && p.workflow_key === "wf05_report"
                        ? t(
                            byId.get(p.source_connection_id)?.provider ===
                              "office"
                              ? "settings.officeReports"
                              : "settings.zohoReports"
                          )
                        : t.has(`settings.workflows.${p.workflow_key}`)
                          ? t(`settings.workflows.${p.workflow_key}`)
                          : t("settings.pairs")}
                    </span>
                    <StatusBadge
                      status={p.status}
                      tone={
                        p.status === "active"
                          ? "teal"
                          : p.status === "paused"
                            ? "gold"
                            : "slate"
                      }
                      label={label(t, "pairStatus", p.status)}
                    />
                  </div>
                  {p.workflow_key === "wf05_report" && !single ? (
                    <JoinRule
                      pair={p.id}
                      manage={manage}
                      onDone={() => done.show(t("settings.templateSaved"))}
                    />
                  ) : null}
                  {p.workflow_key === "wf02_match" ? (
                    <Tolerances
                      pair={p.id}
                      manage={manage}
                      onDone={() => done.show(t("settings.tolerancesSaved"))}
                    />
                  ) : null}
                  {p.paused_reason ? (
                    <p className="text-sm">
                      {label(t, "pausedReason", p.paused_reason)}
                    </p>
                  ) : null}
                  <div className="flex flex-wrap gap-2">
                    {p.workflow_key === "wf01_purchase" ||
                    p.workflow_key === "wf04_stock" ? (
                      <Link
                        href={`/settings/integrations/${p.id}/mappings`}
                        className="inline-flex items-center rounded-lg border px-2.5 text-sm font-medium max-md:min-h-11 md:h-8"
                      >
                        {t("settings.mappings")}
                      </Link>
                    ) : null}
                    {manage && p.status !== "active" ? (
                      <Button
                        className="max-md:min-h-11"
                        aria-label={`${t("settings.activate")}: ${name}`}
                        disabled={write.isPending}
                        onClick={() =>
                          run(
                            (ws) => integrationsPairsActivate(ws, p.id),
                            "settings.activated"
                          )
                        }
                      >
                        {t("settings.activate")}
                      </Button>
                    ) : null}
                    {manage && p.status === "active" ? (
                      <Button
                        variant="outline"
                        className="max-md:min-h-11"
                        aria-label={`${t("settings.pause")}: ${name}`}
                        disabled={write.isPending}
                        onClick={() =>
                          run(
                            (ws) => integrationsPairsPause(ws, p.id),
                            "settings.paused"
                          )
                        }
                      >
                        {t("settings.pause")}
                      </Button>
                    ) : null}
                  </div>
                </li>
              )
            })}
          </ul>
        )}
      </ListCard>

      <ConfirmDialog
        open={disconnecting?.open ?? false}
        onOpenChange={(open) => setDisconnecting((d) => d && { ...d, open })}
        title={t("settings.disconnectTitle", {
          label: disconnecting?.c.label ?? "",
        })}
        description={t("settings.disconnectText")}
        confirm={t("settings.disconnect")}
        cancel={t("card.cancel")}
        disabled={write.isPending}
        onConfirm={() =>
          disconnecting &&
          run(
            (ws) => integrationsConnectionsDisconnect(ws, disconnecting.c.id),
            "settings.disconnected"
          )
        }
      />
    </>
  )
}

/** Whether a secret is stored: only ever the mask or "not stored", never the value. */
function SecretLine({ c }: { c: ConnectionView }) {
  const t = useTranslations("businessApprovals")
  if (c.provider === "office") return null
  const [name, text] = SECRET[c.provider]
  const stored = Boolean(c.secrets[name])
  return (
    <p className="text-sm text-muted-foreground">
      {t(text)}:{" "}
      {stored ? (
        <span className="font-mono" aria-label={t("settings.secretStored")}>
          {MASK}
        </span>
      ) : (
        t("settings.secretNone")
      )}
    </p>
  )
}

/** The last test: every check passed, or each failed check in the API's readable words. */
function Probe({ c }: { c: ConnectionView }) {
  const t = useTranslations("businessApprovals")
  const format = useFormatter()
  if (!c.last_probe || !c.last_probe_at)
    return (
      <p className="text-sm text-muted-foreground">
        {t("settings.neverTested")}
      </p>
    )
  const failed = c.last_probe.filter((p) => !p.ok)
  return (
    <div className="flex flex-col gap-1 text-sm" data-testid="probe">
      <p className="text-muted-foreground">
        {t("settings.lastTest", {
          when: format.dateTime(new Date(c.last_probe_at), {
            dateStyle: "medium",
            timeStyle: "short",
          }),
        })}
      </p>
      {failed.length === 0 ? (
        <p>{t("settings.checksPassed", { n: c.last_probe.length })}</p>
      ) : (
        failed.map((p) => (
          <Notice
            key={p.key}
            variant="warning"
            live={false}
            title={t("settings.checkFailed")}
          >
            {p.detail ?? label(t, "connectionReason", "probe_failed")}
          </Notice>
        ))
      )}
    </div>
  )
}

/**
 * Add a connection, or edit one. The secret input is write-only: it starts empty, and left
 * empty on an edit it sends the mask back, so the API keeps the stored secret.
 */
function ConnectionDialog({
  connection,
  onDone,
}: {
  connection?: ConnectionView & { provider: Provider }
  onDone: () => void
}) {
  const t = useTranslations("businessApprovals")
  const [open, setOpen] = React.useState(false)
  const [provider, setProvider] = React.useState<Provider>(
    connection?.provider ?? "odoo"
  )
  const write = useIntegrationWrite()
  const errors = fieldErrors(write.error)
  const cfg = (connection?.config ?? {}) as Record<
    string,
    string | number | null
  >
  const [secretName, secretLabel] = SECRET[provider]
  const stored = Boolean(connection?.secrets[secretName])
  const title = connection
    ? t("settings.editConnection")
    : t("settings.addConnection")
  const onOpenChange = (o: boolean) => {
    setOpen(o)
    if (!o) write.reset()
  }
  const text = (f: FormData, k: string) => String(f.get(k) ?? "").trim()

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogTrigger
        render={
          connection ? (
            <Button variant="outline" className="max-md:min-h-11" />
          ) : (
            <Button />
          )
        }
        aria-label={connection ? `${title}: ${connection.label}` : undefined}
      >
        {connection ? null : <Plus aria-hidden="true" strokeWidth={1.75} />}
        {title}
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <form
          className="flex flex-col gap-3"
          autoComplete="off"
          onSubmit={(e) => {
            e.preventDefault()
            const f = new FormData(e.currentTarget)
            // Zoho's one secret is both values as JSON; typing either sends both (the API checks them).
            const zohoSecret =
              text(f, "client_secret") || text(f, "refresh_token")
                ? JSON.stringify({
                    client_secret: text(f, "client_secret"),
                    refresh_token: text(f, "refresh_token"),
                  })
                : ""
            const secret =
              provider === "zoho_inventory"
                ? zohoSecret
                : String(f.get("secret") ?? "")
            const config =
              provider === "odoo"
                ? {
                    base_url: text(f, "base_url"),
                    database: text(f, "database") || null,
                  }
                : provider === "erpnext"
                  ? {
                      base_url: text(f, "base_url"),
                      api_key: text(f, "api_key"),
                      company: text(f, "company"),
                      page_size: text(f, "page_size")
                        ? Number(text(f, "page_size"))
                        : null,
                    }
                  : provider === "zoho_inventory"
                    ? {
                        data_centre: text(f, "data_centre"),
                        organization_id: text(f, "organization_id"),
                        client_id: text(f, "client_id"),
                        daily_call_budget: Number(text(f, "daily_call_budget")),
                      }
                    : {
                        rest_domain: text(f, "rest_domain"),
                        environment: text(f, "environment"),
                        client_id: text(f, "client_id"),
                        certificate_id: text(f, "certificate_id"),
                        alg: "ES256",
                      }
            const data = {
              ...(connection ? {} : { provider }),
              label: text(f, "label"),
              config,
              ...(secret
                ? { secrets: { [secretName]: secret } }
                : stored
                  ? { secrets: { [secretName]: MASK } }
                  : {}),
              credential_expires_at: text(f, "expires")
                ? new Date(`${text(f, "expires")}T00:00:00Z`).toISOString()
                : null,
            }
            write.mutate(
              (ws) =>
                connection
                  ? integrationsConnectionsUpdate(ws, connection.id, data)
                  : integrationsConnectionsCreate(ws, data),
              {
                onSuccess: () => {
                  onDone()
                  setOpen(false)
                },
              }
            )
          }}
        >
          {connection ? null : (
            <Field id="conn-provider" label={t("settings.provider")}>
              <select
                className={selectClass}
                value={provider}
                onChange={(e) => setProvider(e.target.value as Provider)}
              >
                {PROVIDERS.map((p) => (
                  <option key={p} value={p}>
                    {label(t, "provider", p)}
                  </option>
                ))}
              </select>
            </Field>
          )}
          <Field
            id="conn-label"
            label={t("settings.label")}
            errors={errors.label}
          >
            <Input name="label" defaultValue={connection?.label} required />
          </Field>
          {provider === "odoo" ? (
            <>
              <Field
                id="conn-base-url"
                label={t("settings.baseUrl")}
                errors={errors["config.base_url"]}
              >
                <Input
                  name="base_url"
                  type="url"
                  defaultValue={cfg.base_url ?? ""}
                  required
                />
              </Field>
              <Field
                id="conn-database"
                label={t("settings.database")}
                errors={errors["config.database"]}
              >
                <Input name="database" defaultValue={cfg.database ?? ""} />
              </Field>
            </>
          ) : provider === "erpnext" ? (
            <>
              <Notice
                variant="info"
                live={false}
                title={t("settings.erpnextHelp")}
              />
              <Field
                id="conn-site-url"
                label={t("settings.siteUrl")}
                errors={errors["config.base_url"]}
              >
                <Input
                  name="base_url"
                  type="url"
                  defaultValue={String(cfg.base_url ?? "")}
                  required
                />
              </Field>
              <Field
                id="conn-api-key"
                label={t("settings.apiKey")}
                errors={errors["config.api_key"]}
              >
                <Input
                  name="api_key"
                  defaultValue={String(cfg.api_key ?? "")}
                  autoComplete="off"
                  required
                />
              </Field>
              <Field
                id="conn-company"
                label={t("settings.company")}
                errors={errors["config.company"]}
              >
                <Input
                  name="company"
                  defaultValue={String(cfg.company ?? "")}
                  required
                />
              </Field>
              <Field
                id="conn-page-size"
                label={t("settings.pageSize")}
                errors={errors["config.page_size"]}
              >
                <Input
                  name="page_size"
                  type="number"
                  min={1}
                  max={500}
                  defaultValue={String(cfg.page_size ?? 100)}
                />
              </Field>
            </>
          ) : provider === "zoho_inventory" ? (
            <>
              <p className="text-sm text-muted-foreground">
                {t("settings.zohoHelp")}
              </p>
              <Field
                id="conn-data-centre"
                label={t("settings.dataCentre")}
                errors={errors["config.data_centre"]}
              >
                <select
                  name="data_centre"
                  className={selectClass}
                  defaultValue={String(cfg.data_centre ?? "com")}
                >
                  {DATA_CENTRES.map(([dc, key]) => (
                    <option key={dc} value={dc}>
                      {t(`settings.dataCentres.${key}`)}
                    </option>
                  ))}
                </select>
              </Field>
              <Field
                id="conn-organization-id"
                label={t("settings.organizationId")}
                errors={errors["config.organization_id"]}
              >
                <Input
                  name="organization_id"
                  inputMode="numeric"
                  defaultValue={String(cfg.organization_id ?? "")}
                  required
                />
              </Field>
              <Field
                id="conn-client-id"
                label={t("settings.zohoClientId")}
                errors={errors["config.client_id"]}
              >
                <Input
                  name="client_id"
                  defaultValue={String(cfg.client_id ?? "")}
                  required
                />
              </Field>
              <Field
                id="conn-daily-budget"
                label={t("settings.dailyBudget")}
                errors={errors["config.daily_call_budget"]}
              >
                <Input
                  name="daily_call_budget"
                  type="number"
                  inputMode="numeric"
                  min={1}
                  max={100000}
                  defaultValue={String(cfg.daily_call_budget ?? 500)}
                  required
                />
              </Field>
            </>
          ) : (
            <>
              <Field
                id="conn-rest-domain"
                label={t("settings.restDomain")}
                errors={errors["config.rest_domain"]}
              >
                <Input
                  name="rest_domain"
                  defaultValue={cfg.rest_domain ?? ""}
                  required
                />
              </Field>
              <Field
                id="conn-environment"
                label={t("settings.environment")}
                errors={errors["config.environment"]}
              >
                <select
                  name="environment"
                  className={selectClass}
                  defaultValue={cfg.environment ?? "production"}
                >
                  <option value="production">{t("settings.production")}</option>
                  <option value="sandbox">{t("settings.sandbox")}</option>
                </select>
              </Field>
              <Field
                id="conn-client-id"
                label={t("settings.clientId")}
                errors={errors["config.client_id"]}
              >
                <Input
                  name="client_id"
                  defaultValue={cfg.client_id ?? ""}
                  required
                />
              </Field>
              <Field
                id="conn-certificate-id"
                label={t("settings.certificateId")}
                errors={errors["config.certificate_id"]}
              >
                <Input
                  name="certificate_id"
                  defaultValue={cfg.certificate_id ?? ""}
                  required
                />
              </Field>
            </>
          )}
          {provider === "zoho_inventory" ? (
            <>
              <Field id="conn-client-secret" label={t("settings.clientSecret")}>
                <Input
                  name="client_secret"
                  type="password"
                  autoComplete="new-password"
                  placeholder={stored ? t("settings.secretStored") : undefined}
                  required={!stored}
                />
              </Field>
              <Field
                id="conn-refresh-token"
                label={t("settings.refreshToken")}
                errors={errors[`secrets.${secretName}`]}
              >
                <Input
                  name="refresh_token"
                  type="password"
                  autoComplete="new-password"
                  placeholder={stored ? t("settings.secretStored") : undefined}
                  required={!stored}
                />
              </Field>
            </>
          ) : (
            <Field
              id="conn-secret"
              label={t(secretLabel)}
              errors={errors[`secrets.${secretName}`]}
            >
              <Input
                name="secret"
                type="password"
                autoComplete="new-password"
                placeholder={stored ? t("settings.secretStored") : undefined}
                required={!stored}
              />
            </Field>
          )}
          <Field
            id="conn-expires"
            label={t("settings.expires")}
            errors={errors.credential_expires_at}
          >
            <Input
              name="expires"
              type="date"
              defaultValue={
                connection?.credential_expires_at?.slice(0, 10) ?? ""
              }
            />
          </Field>
          {write.error && !Object.keys(errors).length ? (
            <Notice variant="error" title={errorText(t, write.error)} />
          ) : null}
          <DialogFooter>
            <Button type="submit" disabled={write.isPending}>
              {t("settings.save")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

const WORKFLOWS: readonly string[] = [
  "wf01_purchase",
  "wf05_report",
  "wf02_match",
  "wf04_stock",
  "wf08_dispatch",
]
// A Zoho Inventory workflow reads one system only: no target connection (contracts §12.8).
const ZOHO_WORKFLOWS: readonly string[] = [
  "wf02_match",
  "wf05_report",
  "wf06_replenish",
  "wf08_dispatch",
]
// Sayla Office alone: reports and replenishment on its own records (contracts §15.9, §15.10).
const OFFICE_WORKFLOWS: readonly string[] = ["wf05_report", "wf06_replenish"]

/**
 * Connect an Odoo connection to a NetSuite connection (WF-01 purchases or WF-05 reports), pick one
 * Zoho Inventory or Sayla Office connection for a single-system workflow, or one Odoo or NetSuite
 * connection for order dispatch (no target, contracts §14).
 */
function PairDialog({
  connections,
  onDone,
}: {
  connections: ConnectionView[]
  onDone: () => void
}) {
  const t = useTranslations("businessApprovals")
  const [open, setOpen] = React.useState(false)
  const [workflow, setWorkflow] = React.useState("wf01_purchase")
  const [source, setSource] = React.useState("")
  const write = useIntegrationWrite()
  const errors = fieldErrors(write.error)
  const of = (p: string) => connections.filter((c) => c.provider === p)
  const dispatch = workflow === "wf08_dispatch"
  const sources = dispatch
    ? [...of("odoo"), ...of("netsuite"), ...of("zoho_inventory")]
    : [
        ...of("odoo"),
        ...of("erpnext"),
        ...of("zoho_inventory"),
        ...of("office"),
      ]
  // The chosen source, or the first allowed one when the list changed under it.
  const src = sources.find((c) => c.id === source)?.id ?? sources[0]?.id ?? ""
  const provider = connections.find((c) => c.id === src)?.provider
  const zoho = provider === "zoho_inventory"
  const office = provider === "office"
  const workflows = zoho
    ? ZOHO_WORKFLOWS
    : office
      ? OFFICE_WORKFLOWS
      : WORKFLOWS
  const wf = workflows.includes(workflow) ? workflow : workflows[0]
  // WF-01 purchases (contracts §12.11) and stock checks (§12.10) may target Zoho Inventory.
  const zohoTarget = wf === "wf01_purchase" || wf === "wf04_stock"
  // WF-01 may also target ERPNext (contracts §13.8).
  const targets = zohoTarget
    ? [
        ...of("netsuite"),
        ...of("zoho_inventory"),
        ...(wf === "wf01_purchase" ? of("erpnext") : []),
      ]
    : of("netsuite")
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        if (!o) write.reset()
      }}
    >
      <DialogTrigger
        render={<Button variant="outline" className="max-md:min-h-11" />}
      >
        <Plus aria-hidden="true" strokeWidth={1.75} />
        {t("settings.addPair")}
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("settings.addPair")}</DialogTitle>
        </DialogHeader>
        <form
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault()
            const f = new FormData(e.currentTarget)
            write.mutate(
              (ws) =>
                integrationsPairsCreate(ws, {
                  workflow_key: wf,
                  source_connection_id: src,
                  ...(zoho || office || dispatch
                    ? {}
                    : { target_connection_id: String(f.get("target")) }),
                }),
              {
                onSuccess: () => {
                  onDone()
                  setOpen(false)
                },
              }
            )
          }}
        >
          <Field
            id="pair-workflow"
            label={t("settings.workflow")}
            errors={errors.workflow_key}
          >
            <select
              name="workflow"
              className={selectClass}
              required
              value={wf}
              onChange={(e) => setWorkflow(e.target.value)}
            >
              {workflows.map((w) => (
                <option key={w} value={w}>
                  {zoho && w === "wf05_report"
                    ? t("settings.zohoReports")
                    : office && w === "wf05_report"
                      ? t("settings.officeReports")
                      : t(`settings.workflows.${w}`)}
                </option>
              ))}
            </select>
          </Field>
          <Field
            id="pair-source"
            label={t("settings.source")}
            errors={errors.source_connection_id}
          >
            <select
              name="source"
              className={selectClass}
              required
              value={src}
              onChange={(e) => setSource(e.target.value)}
            >
              {sources.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.label}
                </option>
              ))}
            </select>
          </Field>
          {zoho || office ? (
            <p className="text-sm text-muted-foreground">
              {t(office ? "settings.officeAlone" : "settings.singleSystem")}
            </p>
          ) : dispatch ? null : (
            <Field
              id="pair-target"
              label={t(
                wf === "wf04_stock"
                  ? "settings.stockTarget"
                  : zohoTarget
                    ? "settings.zohoTarget"
                    : "settings.target"
              )}
              errors={errors.target_connection_id}
            >
              <select
                key={workflow}
                name="target"
                className={selectClass}
                required
              >
                {targets.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.label}
                  </option>
                ))}
              </select>
            </Field>
          )}
          {write.error && !Object.keys(errors).length ? (
            <Notice variant="error" title={errorText(t, write.error)} />
          ) : null}
          <DialogFooter>
            <Button type="submit" disabled={write.isPending}>
              {t("settings.save")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

/**
 * WF-05 report pair: how NetSuite sales orders carry the Odoo sale id (`externalId` template).
 * Read for viewers; saved by managers. The API validates the `{source_id}` placeholder.
 */
function JoinRule({
  pair,
  manage,
  onDone,
}: {
  pair: string
  manage: boolean
  onDone: () => void
}) {
  const t = useTranslations("businessApprovals")
  const ws = useSession((s) => s.workspaceId) ?? ""
  const read = useIntegrationsJoinRulesGet(ws, pair, RULE, {
    query: { enabled: Boolean(ws) },
  })
  const write = useIntegrationWrite()
  const errors = fieldErrors(write.error)
  const saved = read.data?.data.template ?? null
  const [draft, setDraft] = React.useState<string | null>(null)
  const value = draft ?? saved ?? ""
  if (read.isPending) return null
  if (read.isError)
    return <LoadError error={read.error} onRetry={() => void read.refetch()} />
  return (
    <form
      className="flex flex-col gap-2 sm:flex-row sm:items-end"
      onSubmit={(e) => {
        e.preventDefault()
        write.mutate(
          (w) => integrationsJoinRulesSave(w, pair, RULE, { template: value }),
          {
            onSuccess: () => {
              setDraft(null)
              void read.refetch()
              onDone()
            },
          }
        )
      }}
    >
      <Field
        id={`rule-${pair}`}
        label={t("settings.soTemplate")}
        errors={errors.template}
      >
        <Input
          id={`rule-${pair}`}
          className="max-md:min-h-11"
          value={value}
          placeholder="odoo-so-{source_id}"
          readOnly={!manage}
          onChange={(e) => setDraft(e.target.value)}
        />
      </Field>
      {manage ? (
        <Button
          type="submit"
          variant="outline"
          className="max-md:min-h-11"
          disabled={write.isPending || value === (saved ?? "")}
        >
          {t("settings.save")}
        </Button>
      ) : null}
      {saved === null && !value ? (
        <p className="text-sm text-muted-foreground">
          {t("settings.soTemplateMissing")}
        </p>
      ) : null}
    </form>
  )
}

const RULE = "so_external_id_template"

type ToleranceRow = {
  currency_ref: string
  qty_pct: string
  qty_abs: string
  amount_pct: string
  amount_abs_minor: number
}

/** WF-02 quantity tolerances per currency (full replace). No row = exact (D-24). */
function Tolerances({
  pair,
  manage,
  onDone,
}: {
  pair: string
  manage: boolean
  onDone: () => void
}) {
  const t = useTranslations("businessApprovals")
  const ws = useSession((s) => s.workspaceId) ?? ""
  const read = useIntegrationsTolerancesGet(ws, pair, {
    query: { enabled: Boolean(ws) },
  })
  const write = useIntegrationWrite()
  const errors = fieldErrors(write.error)
  const saved = (read.data?.data ?? []) as ToleranceRow[]
  const [draft, setDraft] = React.useState<ToleranceRow[] | null>(null)
  const rows = draft ?? saved
  if (read.isPending) return null
  if (read.isError)
    return <LoadError error={read.error} onRetry={() => void read.refetch()} />
  const set = (
    i: number,
    k: "currency_ref" | "qty_pct" | "qty_abs",
    v: string
  ) => setDraft(rows.map((r, j) => (j === i ? { ...r, [k]: v } : r)))
  return (
    <form
      className="flex flex-col gap-2"
      aria-label={t("settings.tolerances")}
      onSubmit={(e) => {
        e.preventDefault()
        write.mutate(
          (w) => integrationsTolerancesUpdate(w, pair, { tolerances: rows }),
          {
            onSuccess: () => {
              setDraft(null)
              void read.refetch()
              onDone()
            },
          }
        )
      }}
    >
      <p className="text-sm font-medium">{t("settings.tolerances")}</p>
      {rows.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {t("settings.tolerancesNone")}
        </p>
      ) : null}
      {rows.map((r, i) => (
        <div key={i} className="grid grid-cols-3 gap-2">
          {(
            [
              ["currency_ref", "settings.toleranceCurrency"],
              ["qty_pct", "settings.toleranceQtyPct"],
              ["qty_abs", "settings.toleranceQtyAbs"],
            ] as const
          ).map(([k, l]) => (
            <Field
              key={k}
              id={`tol-${pair}-${i}-${k}`}
              label={t(l)}
              errors={errors[`tolerances.${i}.${k}`]}
            >
              <Input
                id={`tol-${pair}-${i}-${k}`}
                className="max-md:min-h-11"
                value={r[k]}
                inputMode={k === "currency_ref" ? "text" : "decimal"}
                readOnly={!manage}
                onChange={(e) => set(i, k, e.target.value)}
              />
            </Field>
          ))}
        </div>
      ))}
      {manage ? (
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="ghost"
            className="max-md:min-h-11"
            onClick={() =>
              setDraft([
                ...rows,
                {
                  currency_ref: "",
                  qty_pct: "0",
                  qty_abs: "0",
                  amount_pct: "0",
                  amount_abs_minor: 0,
                },
              ])
            }
          >
            {t("settings.toleranceAdd")}
          </Button>
          <Button
            type="submit"
            variant="outline"
            className="max-md:min-h-11"
            disabled={write.isPending || draft === null}
          >
            {t("settings.save")}
          </Button>
        </div>
      ) : null}
    </form>
  )
}

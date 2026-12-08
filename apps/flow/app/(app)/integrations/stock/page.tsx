"use client"

import * as React from "react"
import { useSearchParams } from "next/navigation"
import { useLocale, useTranslations } from "next-intl"

import { useIntegrationList } from "@verzo/api-client/business-approvals"
import { useRights } from "@verzo/api-client/rights"
import { useStockScreen } from "@verzo/api-client/stock-checks"
import { Button } from "@verzo/ui/components/button"
import { EmptyState } from "@verzo/ui/components/empty-state"
import type {
  ConnectionView,
  PairView,
} from "@verzo/ui/components/business-approvals/types"
import type { ReviewCaseView } from "@verzo/ui/components/integrations/matching-types"
import { StockScreen } from "@verzo/ui/components/integrations/stock"
import type {
  StockCheckView,
  StockResult,
  StockScopeInputView,
  StockScopeView,
} from "@verzo/ui/components/integrations/stock-types"
import { Notice } from "@verzo/ui/components/notice"
import { Skeleton } from "@verzo/ui/components/skeleton"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/** Cross-system stock: source vs target on hand per item and location pair (WF-04). */
export default function StockChecksPage() {
  // `?pair=` picks the pair; the search params need a Suspense boundary on a static route
  return (
    <React.Suspense fallback={<Skeleton className="h-32" />}>
      <StockChecks />
    </React.Suspense>
  )
}

function StockChecks() {
  const t = useTranslations("stockChecks")
  const locale = useLocale()
  const manage = useRights().may("integration.manage")
  const pairs = useIntegrationList<PairView>("pairs")
  const connections = useIntegrationList<ConnectionView>("connections")
  const options = (pairs.data?.data ?? []).filter(
    (p) => p.workflow_key === "wf04_stock"
  )
  const wanted = useSearchParams().get("pair")
  const [chosen, setChosen] = React.useState<string | null>(null)
  const pair =
    chosen ?? options.find((p) => p.id === wanted)?.id ?? options[0]?.id ?? null
  const picked = options.find((p) => p.id === pair)
  const provider = (id?: string) =>
    connections.data?.data.find((c) => c.id === id)?.provider
  // labels fall back to Odoo → NetSuite until the connections load
  const providers = {
    source: provider(picked?.source_connection_id) ?? "odoo",
    target: provider(picked?.target_connection_id) ?? "netsuite",
  }
  const s = useStockScreen<
    StockScopeView,
    StockCheckView,
    ReviewCaseView,
    StockScopeInputView
  >(pair)
  return (
    <WorkflowPage title={t("title")} intro={t("intro")} say={t("say")}>
      {pairs.isPending ? (
        <Skeleton className="h-32" />
      ) : pairs.isError ? (
        <Notice
          variant="error"
          title={t("loadError")}
          action={
            <Button
              variant="outline"
              size="lg"
              onClick={() => void pairs.refetch()}
            >
              {t("retry")}
            </Button>
          }
        >
          {t("error.unknown")}
        </Notice>
      ) : !pair ? (
        <EmptyState title={t("noPair")} description={t("noPairHint")} />
      ) : (
        <div className="flex max-w-3xl min-w-0 flex-col gap-4">
          {options.length > 1 ? (
            <div className="flex flex-col gap-1">
              <label htmlFor="stock-pair" className="text-sm font-medium">
                {t("pair")}
              </label>
              <select
                id="stock-pair"
                className="h-11 rounded-lg border bg-background px-3"
                value={pair}
                onChange={(e) => setChosen(e.target.value)}
              >
                {options.map((p, i) => (
                  <option key={p.id} value={p.id}>
                    {`${t("pair")} ${i + 1}`}
                  </option>
                ))}
              </select>
            </div>
          ) : null}
          <StockScreen
            s={{
              ...s,
              result: s.result as StockResult | null,
              setResult: (r) => s.setResult(r),
            }}
            t={t}
            locale={locale}
            canManage={manage}
            providers={providers}
          />
        </div>
      )}
    </WorkflowPage>
  )
}

"use client"

import * as React from "react"
import { useSearchParams } from "next/navigation"
import { useLocale, useTranslations } from "next-intl"

import { useIntegrationList } from "@verzo/api-client/business-approvals"
import { useStockScreen } from "@verzo/api-client/stock-checks"
import { Button } from "@verzo/ui/components/button"
import { EmptyState } from "@verzo/ui/components/empty-state"
import type {
  ConnectionView,
  PairView,
} from "@verzo/ui/components/business-approvals/types"
import type { ReviewCaseView } from "@verzo/ui/components/integrations/matching-types"
import {
  StockScreen,
  type StockTarget,
} from "@verzo/ui/components/integrations/stock"
import type {
  StockCheckView,
  StockResult,
  StockScopeInputView,
  StockScopeView,
} from "@verzo/ui/components/integrations/stock-types"
import { Notice } from "@verzo/ui/components/notice"
import { Skeleton } from "@verzo/ui/components/skeleton"
import { PageHead } from "@/components/list"
import { useCan } from "@/lib/can"

/** Cross-system stock: Odoo vs NetSuite or Zoho Inventory on hand per item and location pair (WF-04). */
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
  const manage = useCan("integration.manage")
  const pairs = useIntegrationList<PairView>("pairs")
  const options = (pairs.data?.data ?? []).filter(
    (p) => p.workflow_key === "wf04_stock"
  )
  const wanted = useSearchParams().get("pair")
  const [chosen, setChosen] = React.useState<string | null>(null)
  const pair =
    chosen ?? options.find((p) => p.id === wanted)?.id ?? options[0]?.id ?? null
  const connections = useIntegrationList<ConnectionView>("connections")
  const targetId = options.find((p) => p.id === pair)?.target_connection_id
  const target = connections.data?.data.find((c) => c.id === targetId)
    ?.provider as StockTarget | undefined
  const s = useStockScreen<
    StockScopeView,
    StockCheckView,
    ReviewCaseView,
    StockScopeInputView
  >(pair)
  return (
    <>
      <PageHead
        title={t("title")}
        description={t(target === "zoho_inventory" ? "zoho.intro" : "intro")}
      />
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
            target={target}
          />
        </div>
      )}
    </>
  )
}

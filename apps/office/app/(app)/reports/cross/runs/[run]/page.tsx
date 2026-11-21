"use client"

import * as React from "react"
import { useLocale, useTranslations } from "next-intl"

import { useCrossRun } from "@verzo/api-client/cross-reports"
import { CrossReportRun } from "@verzo/ui/components/integrations/cross-report"
import type {
  CrossRunView,
  MatchState,
} from "@verzo/ui/components/integrations/cross-report-types"
import { PageHead } from "@/components/list"

const PAGE = 50

/** One WF-05 report run: totals, counts, rows with their source records. */
export default function CrossReportRunPage({
  params,
}: {
  params: Promise<{ run: string }>
}) {
  const { run: id } = React.use(params)
  const t = useTranslations("crossReports")
  const locale = useLocale()
  const [filter, setFilter] = React.useState<MatchState | null>(null)
  const [page, setPage] = React.useState(1)
  const run = useCrossRun<CrossRunView>(id, {
    ...(filter ? { match_state: filter } : {}),
    page,
    page_size: PAGE,
  })
  return (
    <>
      <PageHead
        title={t("title")}
        back={{ href: "/reports/cross", label: t("title") }}
      />
      <div className="max-w-3xl">
        <CrossReportRun
          t={t}
          locale={locale}
          run={run}
          filter={filter}
          setFilter={setFilter}
          page={page}
          setPage={setPage}
          pageSize={PAGE}
        />
      </div>
    </>
  )
}

"use client"

import * as React from "react"
import { useRouter } from "next/navigation"
import { useTranslations } from "next-intl"

import { useIntegrationList } from "@verzo/api-client/business-approvals"
import {
  useCreateCrossDefinition,
  useCreateCrossRun,
  useCrossTemplates,
} from "@verzo/api-client/cross-reports"
import type {
  ConnectionView,
  PairView,
} from "@verzo/ui/components/business-approvals/types"
import {
  CrossReportForm,
  isOffice,
} from "@verzo/ui/components/integrations/cross-report"
import type { CrossTemplateView } from "@verzo/ui/components/integrations/cross-report-types"
import { PageHead } from "@/components/list"

/** WF-05: run an Odoo vs NetSuite report, or save it for the exceptions email. */
export default function CrossReportsPage() {
  const t = useTranslations("crossReports")
  const router = useRouter()
  const templates = useCrossTemplates<CrossTemplateView>()
  const pairs = useIntegrationList<PairView>("pairs")
  const connections = useIntegrationList<ConnectionView>("connections")
  const run = useCreateCrossRun()
  const save = useCreateCrossDefinition()
  const options = (pairs.data?.data ?? [])
    .filter((p) => p.workflow_key === "wf05_report" && p.status === "active")
    .map((p, i) => ({
      id: p.id,
      label: `${t("pair")} ${i + 1}`,
      office: isOffice(connections.data?.data, p.source_connection_id),
    }))
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <div className="max-w-2xl">
        <CrossReportForm
          t={t}
          templates={
            pairs.isError
              ? { ...templates, isError: true, error: pairs.error }
              : templates
          }
          pairs={options}
          busy={run.isPending || save.isPending}
          error={run.error ?? save.error}
          saved={save.isSuccess}
          onRun={(v) =>
            run.mutate(v, {
              onSuccess: (r) =>
                router.push(`/reports/cross/runs/${r.data.report_run_id}`),
            })
          }
          onSave={({ template_key, pair_id, date_from, date_to }) =>
            save.mutate({
              template_key,
              pair_id,
              params: { date_from, date_to },
              saved: true,
            })
          }
        />
      </div>
    </>
  )
}

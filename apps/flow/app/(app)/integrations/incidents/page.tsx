"use client"

import { useLocale, useTranslations } from "next-intl"

import {
  useIncidents,
  useIncidentsScreen,
} from "@verzo/api-client/business-approvals"
import { IncidentsScreen } from "@verzo/ui/components/business-approvals/incidents-screen"
import type {
  IncidentDetailView,
  IncidentView,
} from "@verzo/ui/components/business-approvals/types"
import { WorkflowPage } from "@/components/workflows/workflow-page"
import {
  HubLink,
  NeedsYou,
  SayHint,
} from "@/components/workflows/screen-extras"

/** Sync problems (WF-03) in Flow: writes that did not arrive, were refused or changed. */
export default function SyncProblemsPage() {
  const t = useTranslations("businessApprovals")
  const locale = useLocale()
  const s = useIncidentsScreen<IncidentView, IncidentDetailView>()
  // The screen's own query when no filter is set, so no extra request.
  const open = useIncidents<IncidentView>({ status: "open" }).data?.meta.total
  return (
    <WorkflowPage title={t("incidents.title")} intro={t("incidents.intro")}>
      <HubLink label={t("incidents.flowPage.back")} />
      <NeedsYou
        lead={t("incidents.flowPage.lead")}
        none={t("incidents.flowPage.none")}
        items={
          open === undefined
            ? null
            : open
              ? [t("incidents.flowPage.open", { n: open })]
              : []
        }
      />
      <SayHint text={t("incidents.flowPage.say")} />
      <IncidentsScreen
        s={s}
        t={t}
        locale={locale}
        runHref={(i) =>
          i.approval_request_id ? "/approvals/purchases" : undefined
        }
      />
    </WorkflowPage>
  )
}

"use client"

import { useTranslations } from "next-intl"

import { useItemOnboardingScreen } from "@verzo/api-client/item-onboarding"
import { ItemOnboardingScreen } from "@verzo/ui/components/integrations/item-onboarding"
import type {
  ItemEntityView,
  ItemProposalView,
} from "@verzo/ui/components/integrations/item-onboarding-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"
import { HubLink } from "@/components/workflows/screen-extras"

/** New items (WF-15) in Flow: one item into every ERP of the group, one approval, one create per ERP. */
export default function ItemOnboardingPage() {
  const t = useTranslations("itemOnboarding")
  const s = useItemOnboardingScreen<ItemEntityView, ItemProposalView>()
  return (
    <WorkflowPage title={t("title")} intro={t("intro")}>
      <HubLink label={t("flowPage.back")} />
      <ItemOnboardingScreen s={s} t={t} approvalsHref="/approvals/purchases" />
    </WorkflowPage>
  )
}

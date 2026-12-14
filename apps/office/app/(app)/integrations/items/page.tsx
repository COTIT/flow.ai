"use client"

import { useTranslations } from "next-intl"

import { useItemOnboardingScreen } from "@sayla/api-client/item-onboarding"
import { ItemOnboardingScreen } from "@sayla/ui/components/integrations/item-onboarding"
import type {
  ItemEntityView,
  ItemProposalView,
} from "@sayla/ui/components/integrations/item-onboarding-types"
import { PageHead } from "@/components/list"

/** New items (WF-15): one item into every ERP of the group, one approval, one create per ERP. */
export default function ItemOnboardingPage() {
  const t = useTranslations("itemOnboarding")
  const s = useItemOnboardingScreen<ItemEntityView, ItemProposalView>()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <ItemOnboardingScreen s={s} t={t} approvalsHref="/approvals/purchases" />
    </>
  )
}

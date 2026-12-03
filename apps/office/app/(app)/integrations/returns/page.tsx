"use client"

import { useTranslations } from "next-intl"

import { useCustomerReturnsScreen } from "@verzo/api-client/customer-returns"
import { CustomerReturnsScreen } from "@verzo/ui/components/integrations/customer-returns"
import type {
  ReturnEntityView,
  ReturnProposalView,
} from "@verzo/ui/components/integrations/customer-returns-types"
import { PageHead } from "@/components/list"

/** Customer returns (WF-22): return receipt in the stock ERP, then the credit note, one approval. */
export default function CustomerReturnsPage() {
  const t = useTranslations("customerReturns")
  const s = useCustomerReturnsScreen<ReturnEntityView, ReturnProposalView>()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <CustomerReturnsScreen s={s} t={t} approvalsHref="/approvals/purchases" />
    </>
  )
}

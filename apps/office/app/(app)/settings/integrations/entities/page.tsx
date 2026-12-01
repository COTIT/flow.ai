"use client"

import { useTranslations } from "next-intl"

import { useGroupEntitiesScreen } from "@verzo/api-client/intercompany"
import { GroupEntitiesScreen } from "@verzo/ui/components/integrations/group-entities"
import type {
  CounterpartyView,
  EntityView,
} from "@verzo/ui/components/integrations/intercompany-types"
import { PageHead } from "@/components/list"

/** Group entities (Y1): which ERP company is which legal entity, and its intercompany partners. */
export default function GroupEntitiesPage() {
  const t = useTranslations("intercompany")
  const s = useGroupEntitiesScreen<
    EntityView,
    CounterpartyView,
    { id: string; provider: string; label: string }
  >()
  return (
    <>
      <PageHead
        title={t("entities.title")}
        description={t("entities.pageIntro")}
      />
      <GroupEntitiesScreen s={s} t={t} />
    </>
  )
}

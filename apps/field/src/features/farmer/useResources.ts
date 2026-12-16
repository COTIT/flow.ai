import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { farmLoansList } from '@sayla/api-client/endpoints/farm-loans'
import type { LoanProductResource } from '@sayla/api-client/model'

import { workspaceId } from '@/app/workspace'
import { allPages } from '@/features/farmer/pages'
import { queryKeys } from '@/lib/queryKeys'

export interface LoanItem extends LoanProductResource {
  name: string
  description: string | null
}

/**
 * Loan LISTINGS in the resource catalogue — read by the farmer's Resources screen and the ops
 * catalogue alike; every farm member of the account reads them.
 *
 * A listing only: a name, a description and an INDICATIVE range in integer minor units. The API
 * holds no interest, deposit, term or repayment, because research item C is unresolved.
 */
export function useLoanProducts(includeRetired = false) {
  const { i18n } = useTranslation()
  const query = useQuery({
    queryKey: [...queryKeys.loanProducts(), ...(includeRetired ? ['all'] : [])],
    queryFn: () => {
      const workspace = workspaceId()
      return allPages((params) => farmLoansList(workspace, { ...(!includeRetired && { active: true }), ...params }))
    },
    staleTime: 5 * 60_000,
  })
  const sw = i18n.resolvedLanguage === 'sw'
  const items: LoanItem[] = (query.data ?? []).map((row) => ({
    ...row,
    name: sw ? row.name_sw : row.name_en,
    description: sw ? row.description_sw : row.description_en,
  }))
  return { ...query, items }
}

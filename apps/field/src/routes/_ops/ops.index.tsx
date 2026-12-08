import { createFileRoute } from '@tanstack/react-router'

import { OpsHomeScreen } from '@/features/ops/OpsHomeScreen'
import { featureNoticeSearch } from '@/lib/features'

export const Route = createFileRoute('/_ops/ops/')({
  validateSearch: featureNoticeSearch,
  component: OpsHomeScreen,
})

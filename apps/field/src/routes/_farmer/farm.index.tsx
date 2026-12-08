import { createFileRoute } from '@tanstack/react-router'

import { FarmHomeScreen } from '@/features/farmer/FarmHomeScreen'
import { featureNoticeSearch } from '@/lib/features'

export const Route = createFileRoute('/_farmer/farm/')({
  validateSearch: featureNoticeSearch,
  component: FarmHomeScreen,
})

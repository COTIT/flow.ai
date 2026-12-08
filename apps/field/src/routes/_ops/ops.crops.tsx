import { createFileRoute } from '@tanstack/react-router'

import { CropsScreen } from '@/features/ops/CropsScreen'

export const Route = createFileRoute('/_ops/ops/crops')({
  component: CropsScreen,
})

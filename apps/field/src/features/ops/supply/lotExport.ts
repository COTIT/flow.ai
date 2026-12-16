import type { BatchResource, SupplyTransferResource } from '@sayla/api-client/model'

/** Transfer references use the globally unique public code. Display codes can repeat. */
export function transfersFor(batch: BatchResource, transfers: SupplyTransferResource[]) {
  return transfers.filter(row => row.direction === 'outgoing' && row.from_lot.public_code === batch.lot.public_code)
}

import type { CropResource } from '@sayla/api-client/model'

type CropLimit = Pick<CropResource, 'measured_by' | 'kg_per_ha_limit' | 'kg_per_tree_limit'>
type Measure = { area_ha: string | number | null; tree_count: string | number | null }

export function harvestLimit(cycle: Measure, crop?: CropLimit): number | null {
  if (crop?.measured_by === 'tree_count' && crop.kg_per_tree_limit && cycle.tree_count != null) {
    return Number(crop.kg_per_tree_limit) * Number(cycle.tree_count)
  }
  if (crop?.measured_by === 'area' && crop.kg_per_ha_limit && cycle.area_ha != null) {
    const area = Math.round(Number(`${cycle.area_ha}e4`)) / 10_000
    return Number(crop.kg_per_ha_limit) * area
  }
  return null
}

export function exceedsLimit(kg: string, limit?: number | null): boolean {
  // Saved yields have two decimal places. Avoid floating-point noise at the limit.
  return limit != null && Math.round(Number(`${kg.trim()}e2`)) > Number((limit * 100).toFixed(4))
}

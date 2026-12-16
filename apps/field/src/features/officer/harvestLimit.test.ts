import { expect, test } from 'vitest'
import { exceedsLimit, harvestLimit } from './harvestLimit'

test('only a configured limit for the active measure applies', () => {
  const cycle = { tree_count: 8, area_ha: '1.6' }
  const crop = { kg_per_tree_limit: '4.50', kg_per_ha_limit: '110.00' }
  expect(harvestLimit(cycle, { measured_by: 'unit_count', ...crop })).toBeNull()
  expect(harvestLimit(cycle, { measured_by: 'area' })).toBeNull()
  expect(harvestLimit(cycle, { measured_by: 'tree_count', ...crop })).toBe(36)
  expect(harvestLimit(cycle, { measured_by: 'area', ...crop })).toBe(176)
  expect(harvestLimit({ ...cycle, area_ha: '1.59999' }, { measured_by: 'area', ...crop })).toBe(176)
  expect(exceedsLimit('1.005', 1)).toBe(true)
  expect(exceedsLimit('176', 176)).toBe(false)
  expect(exceedsLimit('176.01', 176)).toBe(true)
  expect(exceedsLimit('176.01', null)).toBe(false)
})

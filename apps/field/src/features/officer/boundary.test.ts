import { expect, test } from 'vitest'
import { coordinates, checkPosition, measure } from './boundary'

test('decimal commas and missing signs, village distance and invalid coordinates', () => {
  expect(coordinates('-8,90','33,45')).toEqual([-8.9,33.45])
  expect(coordinates('', '35')).toBeNull()
  expect(coordinates('5,1,5', '35')).toBeNull()
  expect(checkPosition([8.9,33.45])).toBe(true)
  expect(checkPosition([-8.9,33.45], [-8.9,33.5])).toBe(false)
  expect(checkPosition([-8.9,33.45], [-8.9,35.5])).toBe(true)
})

test('area agrees with API, crossed edges and lines are rejected', () => {
  expect(measure([[-8,35],[-8,35.001],[-8.001,35.001],[-8.001,35]]).ha).toBeCloseTo(1.2244, 3)
  expect(measure([[-8,35],[-8.001,35.001],[-8,35.001],[-8.001,35]]).ha).toBe(0)
  expect(measure([[0,0],[0,1],[0,2]]).ha).toBe(0)
})

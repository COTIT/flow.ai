import { expect, it } from 'vitest'
import { Workbook } from 'exceljs'
import { workbook } from './workbook'

it('keeps untrusted labels literal and quantities numeric in Excel', async () => {
  const bytes = await workbook([['Lot', 'kg'], ['=1+1', 2.5]], 'lots')
  const copy = new Workbook()
  await copy.xlsx.load(bytes)
  const sheet = copy.worksheets[0]
  expect(sheet.getCell('A2').value).toBe('=1+1')
  expect(sheet.getCell('B2').value).toBe(2.5)
  expect(sheet.rowCount).toBe(2)
})

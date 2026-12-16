export type Rows = (string | number)[][]

export async function workbook(rows: Rows, name: string) {
  const { Workbook } = await import('exceljs')
  const book = new Workbook()
  const sheet = book.addWorksheet(name, { views: [{ state: 'frozen', ySplit: 1 }] })
  // ExcelJS stores strings as literal text, including values beginning with '='.
  sheet.addRows(rows)
  sheet.columns.forEach(column => { column.width = 26 })
  sheet.getRow(1).font = { bold: true }
  sheet.autoFilter = { from: { row: 1, column: 1 }, to: { row: 1, column: rows[0].length } }
  return book.xlsx.writeBuffer()
}

import { createContext, useContext } from 'react'

/**
 * Opens the shell's one bug-report sheet. Null when nobody is signed in (a report is filed under
 * the session), so a control that would do nothing is not rendered at all.
 */
export const BugReportContext = createContext<(() => void) | null>(null)

export const useReportBug = () => useContext(BugReportContext)

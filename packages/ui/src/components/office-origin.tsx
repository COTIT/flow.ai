"use client"

import { createContext } from "react"

/** undefined inside Office, null when a separate host has no Office address. */
export const OfficeOrigin = createContext<string | null | undefined>(undefined)

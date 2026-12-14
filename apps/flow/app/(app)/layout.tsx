import { connection } from "next/server"

import { SignedIn } from "@/components/signed-in"
import { exactOrigin } from "@/lib/links"

/** Read per request, never at build: one Flow image serves staging and production. */
export default async function AppLayout({
  children,
}: {
  children: React.ReactNode
}) {
  await connection()
  const office =
    exactOrigin(process.env.OFFICE_PUBLIC_URL) ??
    (process.env.NODE_ENV === "development" ? "http://localhost:3001" : null)
  const support =
    process.env.ASSISTANT_SUPPORT_EMAIL?.trim() || "romeo@cotit.eu"
  return (
    <SignedIn office={office} support={support}>
      {children}
    </SignedIn>
  )
}

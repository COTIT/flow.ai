import { redirect } from "next/navigation"

/** The assistant moved to Flow; only /voice/secure stays in Office. */
export default function VoicePage() {
  redirect("/")
}

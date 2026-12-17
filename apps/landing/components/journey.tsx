import { Viewer } from "./viewer"
import { Chapters } from "./chapters"
import type { Lang, Text, Tour } from "@/lib/site"

export function Journey({
  t,
  lang,
  tour,
}: {
  t: Text
  lang: Lang
  tour: Tour
}) {
  return (
    <div id="journey">
      <Viewer t={t} lang={lang} tourCopy={tour} />
      <Chapters t={t} lang={lang} />
    </div>
  )
}

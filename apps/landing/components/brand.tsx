import { SaylaLogo } from "@sayla/ui/components/logo"
import { buttonVariants } from "@sayla/ui/components/button"
import { AudioLines, Monitor, ShoppingBag, CodeXml } from "lucide-react"
export const icons = {
  flow: AudioLines,
  till: Monitor,
  shop: ShoppingBag,
  api: CodeXml,
}
export const primary = buttonVariants({ size: "lg", className: "cta" })
export function Logo({ home }: { home: string }) {
  return (
    <a href={home} className="logo">
      <SaylaLogo />
    </a>
  )
}

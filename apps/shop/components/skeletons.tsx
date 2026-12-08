import { Skeleton } from "@verzo/ui/components/skeleton"
import { cn } from "@verzo/ui/lib/utils"

import { card, warm } from "@/lib/look"

// First visit only: a revisit shows the saved page instead (components/cached-page.tsx).
const bone = (className: string) => (
  <Skeleton className={cn("motion-reduce:animate-none", className)} />
)

// A full load streams the skeleton before the page (status and layout already sent). At
// least a screen tall, so the footer starts below the fold and the page's arrival moves
// nothing in view (no layout shift); the gaps are main's.
function Busy({ children }: { children: React.ReactNode }) {
  return (
    <div
      aria-busy="true"
      data-page-skeleton
      className="flex min-h-svh flex-col gap-5 md:gap-7"
    >
      {children}
    </div>
  )
}

function ProductTiles({ count }: { count: number }) {
  return (
    <ul className="afm-product-grid grid grid-cols-2 gap-3 md:grid-cols-3 md:gap-5 lg:grid-cols-4">
      {Array.from({ length: count }, (_, i) => (
        <li key={i} className={cn(card, "gap-3 overflow-hidden p-0 md:p-0")}>
          {bone("aspect-[4/3] w-full rounded-none")}
          <div className="flex flex-col gap-2 p-4">
            {bone("h-3 w-1/3")}
            {bone("h-5 w-3/4")}
            {bone("h-4 w-1/2")}
          </div>
        </li>
      ))}
    </ul>
  )
}

export function CatalogueSkeleton() {
  return (
    <Busy>
      <section className={cn(card, warm, "gap-4 md:gap-5 md:p-8")}>
        {bone("h-9 w-56 max-w-full")}
        {bone("h-4 w-80 max-w-full")}
        <div className="flex flex-wrap gap-2">
          {["w-20", "w-24", "w-16", "w-28"].map((w) => (
            <Skeleton
              key={w}
              className={cn("h-9 rounded-full motion-reduce:animate-none", w)}
            />
          ))}
        </div>
      </section>
      <section className="flex flex-col gap-4">
        {bone("h-7 w-40")}
        <ProductTiles count={8} />
      </section>
    </Busy>
  )
}

export function ProductSkeleton() {
  return (
    <Busy>
      {bone("h-5 w-40")}
      <section className="grid grid-cols-12 gap-3 md:gap-4">
        <div className={cn(card, "col-span-12 p-3 md:col-span-7 md:p-3")}>
          {bone("aspect-square w-full")}
        </div>
        <div className={cn(card, "col-span-12 gap-[18px] md:col-span-5")}>
          {bone("h-3 w-24")}
          {bone("h-8 w-3/4")}
          {bone("h-4 w-full")}
          {bone("h-8 w-32")}
          {bone("h-11 w-full")}
        </div>
        <div className={cn(card, "col-span-12 gap-3")}>
          {bone("h-7 w-32")}
          {bone("h-4 w-full")}
          {bone("h-4 w-2/3")}
        </div>
      </section>
    </Busy>
  )
}

export function HomeSkeleton() {
  return (
    <Busy>
      <section className={cn(card, warm, "gap-4 md:p-8")}>
        {bone("h-3 w-24")}
        {bone("h-10 w-2/3")}
        {bone("h-4 w-full max-w-xl")}
        {bone("h-11 w-40")}
      </section>
      <section className="flex flex-col gap-4">
        {bone("h-7 w-48")}
        <ProductTiles count={4} />
      </section>
    </Busy>
  )
}

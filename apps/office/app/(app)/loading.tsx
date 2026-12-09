import { Skeleton } from "@verzo/ui/components/skeleton"

/** Shown the moment a menu link is pressed, while the next screen loads. */
export default function Loading() {
  return (
    <div aria-busy="true" className="flex flex-col gap-4">
      <Skeleton className="h-8 w-56" />
      <Skeleton className="h-40 w-full" />
    </div>
  )
}

import { Loader2 } from "lucide-react"

/** Inline progress for a background refresh. Keep the current content interactive. */
export function RefreshStatus({
  label,
  ...props
}: { label: string } & React.ComponentPropsWithoutRef<"span">) {
  return (
    <span
      {...props}
      role="status"
      className="inline-flex items-center gap-1.5 text-[13px] text-muted-foreground"
    >
      <Loader2
        aria-hidden
        className="size-3.5 animate-spin motion-reduce:animate-none"
      />
      <span className="max-md:sr-only">{label}</span>
    </span>
  )
}

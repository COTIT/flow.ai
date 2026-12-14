import type { ComponentProps } from "react"
import { cn } from "cn"

// "Just say la." mark (investor deck, slide 1): two rounded halves facing each other.
const halves = [
  "M8 13C14 12 20 15 24 19Q14 32 24 46C20 51 14 54 8 54C4 54 2 51 2 47V20C2 16 4 13 8 13Z",
  "M32 15C34 12 46 5 54 4C59 3 62 6 62 11V55C62 60 59 62 54 62H40C35 62 31 60 33 56Q46 35 32 15Z",
]

type LogoProps = ComponentProps<"svg"> & {
  /** `onDark` is for dark or photographic backgrounds in either theme. */
  tone?: "auto" | "onDark"
}

function Logo({ tone = "auto", className, ...props }: LogoProps) {
  return (
    <svg
      viewBox="0 0 300 64"
      role="img"
      aria-label="Just say la."
      className={cn("h-8 w-auto min-w-[100px] shrink-0", className)}
      {...props}
    >
      <g className={tone === "onDark" ? "fill-[#8fd3c1]" : "fill-primary"}>
        {halves.map((d) => (
          <path key={d} d={d} />
        ))}
      </g>
      {/* Wordmark in the app font; textLength keeps the lockup width fixed whatever the font. */}
      <text
        x="78"
        y="46"
        fontSize="40"
        fontWeight="700"
        textLength="218"
        lengthAdjust="spacingAndGlyphs"
        fill="currentColor"
        className={tone === "onDark" ? "text-white" : "text-foreground"}
      >
        Just say la.
      </text>
    </svg>
  )
}

function LogoIcon({ className, ...props }: ComponentProps<"svg">) {
  return (
    <svg
      viewBox="0 0 64 64"
      role="img"
      aria-label="Sayla"
      className={cn("size-8 shrink-0 fill-primary", className)}
      {...props}
    >
      {halves.map((d) => (
        <path key={d} d={d} />
      ))}
    </svg>
  )
}

/** The original spectrum wordmark switches artwork with the Sayla theme. */
function SaylaLogo({ className }: { className?: string }) {
  return (
    <span
      role="img"
      aria-label="Sayla"
      className={cn("sayla-wordmark", className)}
    />
  )
}

export { Logo, LogoIcon, SaylaLogo }

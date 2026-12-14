// The till never animates. Run after `next build`: fails when animation code reached the browser
// bundle (.next/static), or when the stylesheet lost the rule that switches every CSS transition and
// animation off. @keyframes from shared CSS may stay in the file: under that rule nothing can run them.
import { readdirSync, readFileSync } from "node:fs"
import { join, relative } from "node:path"
import process from "node:process"
import { fileURLToPath } from "node:url"

/** Animation code in JS: the `island` wrapper of @sayla/ui and the motion library. */
const MARKERS = ["data-motion", "framer-motion", "motion/react"]

/** app/till.css's last rule as the minifier writes it. */
export const KILL_RULE =
  ".till-app *,.till-app :before,.till-app :after{transition:none!important;animation:none!important}"

/** Problems found under a `.next/static` folder; empty when the bundle is still. */
export function findMotion(dir) {
  // Webpack may put route chunks under a directory named sw.js.
  const files = readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(dir, join(entry.parentPath, entry.name)))
  const problems = files
    .filter((f) => f.endsWith(".js"))
    .flatMap((f) => {
      const text = readFileSync(join(dir, f), "utf8")
      return MARKERS.filter((m) => text.includes(m)).map((m) => `${f}: ${m}`)
    })
  const killed = files
    .filter((f) => f.endsWith(".css"))
    .some((f) => {
      const css = readFileSync(join(dir, f), "utf8")
      // Webpack sorts pseudo-selectors alphabetically.
      return css.includes(KILL_RULE) || css.includes(
        KILL_RULE.replace(":before,.till-app :after", ":after,.till-app :before")
      )
    })
  return killed
    ? problems
    : [...problems, "no stylesheet carries the till's no-animation rule"]
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const dir = fileURLToPath(new URL("../.next/static", import.meta.url))
  const problems = findMotion(dir)
  if (problems.length) {
    console.error(
      `Animation found in the till bundle (${relative(process.cwd(), dir)}):\n  ${problems.join("\n  ")}`
    )
    process.exit(1)
  }
  console.log("no-motion: the till bundle has no animation code")
}

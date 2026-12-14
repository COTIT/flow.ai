import { nextJsConfig } from "@sayla/eslint-config/next-js"

/** @type {import("eslint").Linter.Config} */
export default [...nextJsConfig, { ignores: ["public/voice-audio/**"] }]

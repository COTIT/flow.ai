import localFont from "next/font/local"

/**
 * Inter, the Sayla typeface (OFL, see ../fonts/Inter-LICENSE.txt). Put `fontSans.variable` on <html>.
 * From github.com/rsms/inter tag v4.1 (docs/font-files), sha256:
 * InterVariable.woff2        693b77d4f32ee9b8bfc995589b5fad5e99adf2832738661f5402f9978429a8e3
 * InterVariable-Italic.woff2 e564f652916db6c139570fefb9524a77c4d48f30c92928de9db19b6b5c7a262a
 * LICENSE.txt                262481e844521b326f5ecd053e59b98c8b2da78c8ee1bdbb6e8174305e54935a
 * Poppins TTFs stay for PDF/Excel/OG exports, which cannot read woff2.
 */
export const fontSans = localFont({
  src: [
    { path: "../fonts/InterVariable.woff2", weight: "100 900", style: "normal" },
    { path: "../fonts/InterVariable-Italic.woff2", weight: "100 900", style: "italic" },
  ],
  variable: "--font-sans",
  fallback: ["system-ui", "-apple-system", "Segoe UI", "Roboto", "sans-serif"],
  display: "swap",
})

/** Poppins (OFL, ../fonts/OFL.txt) as --font-sans for AFM's storefront, which keeps its own look. */
export const fontPoppins = localFont({
  src: [
    { path: "../fonts/Poppins-Regular.ttf", weight: "400", style: "normal" },
    { path: "../fonts/Poppins-Italic.ttf", weight: "400", style: "italic" },
    { path: "../fonts/Poppins-Medium.ttf", weight: "500", style: "normal" },
    { path: "../fonts/Poppins-SemiBold.ttf", weight: "600", style: "normal" },
    { path: "../fonts/Poppins-Bold.ttf", weight: "700", style: "normal" },
    { path: "../fonts/Poppins-ExtraBold.ttf", weight: "800", style: "normal" },
  ],
  variable: "--font-sans",
  display: "swap",
})

/** Only known register screens can be restored after Office sign-in. */
export function loginPath(next: string | null) {
  return next &&
    ["/sale", "/drawer", "/drawer/adjust", "/queue", "/returns"].includes(next)
    ? next
    : "/sale"
}

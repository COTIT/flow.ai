# Farmer logins

Farmers sign in with the phone their officer registered and a temporary password the officer issues. They must choose their own password at first sign-in. After activation, an operator can also enable SMS sign-in for phone-only accounts. Code: `src/modules/farm_logins/`, migration `farm_logins`.

## Accounts

- A farmer's account is a `users` row with `phone` (`+255…`) and **no email**. `users.email` is nullable now; every account has an email, a phone, or both (`users_email_or_phone`). One account per phone (`users_phone_unique`).
- `users.must_change_password` is set when an officer issues a temporary password, and cleared only by a real change.
- The account is linked to its person (`farm_persons.user_id`) and gets a `farmer` role in the person's village.
- **Phone-only accounts reach farm routes and nothing else.**
  - The account routes (`GET /v1/me`, `GET /v1/me/workspaces`, `POST /v1/invites`, `POST /v1/email/verification-notification`) answer `403`.
  - Workspace routes answer `404` because farmers are not workspace members. That includes products, invoices, relations and invites, both listing and creating.
  - `POST /v1/logout` works.
  - Workspace create is the email signup, so a phone can't create one (`422` on the email).
- `UserResource.email`, `UserEmailResource.email` and `InviteResource.invited_by` are nullable in the spec, since an account may have no email. Workspace members always have one in practice: farmers never become members.

## Issue or reset: `POST /v1/workspace/{workspace}/farm/persons/{person}/login`

Field staff of the person's village. A farmer gets `403`, another village or an unknown person `404`, no token `401`.

- First call: creates the account (name from the person, phone from the person, a six-digit single-use activation PIN valid for ten minutes), links it, grants the farmer role. `kind: "initial"`.
- Later calls: a new activation PIN, `must_change_password` set again, and **every session of the farmer ended**. The sign-in lock on that phone is cleared. `kind: "reset"`.
- Reply `201 {"data": {phone, temp_password, kind}}`. The password is in this reply and nowhere else; only its argon2 hash is stored.
- Refusals (`422 {"message"}`, shown as written):
  - `add a phone number before issuing a login`
  - `this phone number already has an app login`: another account, in any workspace, signs in with this phone.
  - `this person signs in as staff: their password cannot be reset here`: the linked account has an email or a staff role.
- Every issue is in `farm_login_issues`, which is append-only, with the officer.

## History: `GET /v1/workspace/{workspace}/farm/persons/{person}/login-history`

Field staff of the person's village. Newest first, at most 100: `[{issued_at, kind, issued_by {id, name}, must_change_password}]`.

## Sign in: `POST /v1/farm/login`

Public, behind the IP rate limit.

```json
{ "phone": "0712 345 678", "password": "…" }
```

- Any spelling of the phone works; it is normalised first.
- `200 {"data": {access_token, token_type: "Bearer", must_change_password, memberships: [{workspace_id, role, village_id}]}}`. The token is an ordinary bearer token.
- An unknown phone, junk in the phone field, or a wrong password all get the same `401` body, with the same argon2 work.
- **Lockout:** 10 attempts on one phone in 15 minutes, then `429` even with the right password, with `Retry-After` in seconds (when the lock lifts by itself; same rule as `/v1/login`). Unknown phones lock the same way. An officer's reset clears the lock.
- Email accounts don't sign in here.

## Choose a password: `POST /v1/farm/password`

The signed-in phone account. Email accounts get `403`.

```json
{ "current_password": "…", "password": "…" }
```

- `current_password` must match (`422` on `current_password`).
- The new password may not be the temporary one (`choose a new password first`).
- The farmer rule (NIST 800-63B style, no composition rule):
  - 8 to 128 characters;
  - not one character repeated;
  - not a straight run (`12345678`, `abcdefgh`, `87654321`);
  - not an obvious word (`password`, `nenosiri`, …);
  - not containing the last 7 digits of the farmer's phone.
- `204`; `must_change_password` is cleared. Other sessions stay signed in.
- Staff passwords keep the staff rule (`auth::password::violations`).

## The signed-in account: `GET /v1/farm/me`

For phone (farmer) and email (staff) tokens alike. No token: `401`.

```json
{ "data": {
  "user": { "id": "uuid", "name": "Neema Mwakalinga", "email": null, "phone": "+255712000001" },
  "locale": "sw",
  "must_change_password": false,
  "memberships": [ { "id": "uuid", "workspace_id": "uuid", "workspace_name": "ruaha", "display_name": "Ruaha Coffee Co-op",
                     "role": "farmer", "village_id": "uuid", "village_name": "Ilundo", "person_id": "uuid" } ]
} }
```

- `memberships` holds the caller's own **live** farm roles across all workspaces; revoked ones are left out.
- A staff role (field officer, ops, admin) is listed only while the caller is an active member of that workspace, the same rule as the farm guard.
- `person_id` is the caller's registered person in that workspace, or `null`.
- `locale` is `sw`, `en` or `nl`. Farmer accounts start with `sw`, others with `en`.
- The farmer sign-in reply (`POST /v1/farm/login`) carries the same `memberships` shape.

## Choose the language: `PATCH /v1/farm/me`

`{ "locale": "sw" | "en" | "nl" }` → `204`. Any other value, or any other field: `422`.

## Optional Google sign-in for Field staff

Disabled by default. Use the same public Google web client ID for the API environment variable `GOOGLE_CLIENT_ID` and the Field build variable `VITE_GOOGLE_CLIENT_ID`. Register the exact HTTPS Field origin in [Google Identity Services](https://developers.google.com/identity/gsi/web/guides/get-google-api-clientid). Keep Field and its `/v1` proxy on the same origin. Allow the official GIS script and frames in the site’s content security policy. The API needs outbound HTTPS to Google’s public signing keys. No client secret is needed.

A trusted operator must independently verify the immutable [Google subject](https://developers.google.com/identity/gsi/web/guides/verify-google-id-token) and the intended local staff account. Do not accept a subject copied from an unverified token. Provision only the confirmed account with a parameterized update and require exactly one returned row.

```sql
UPDATE users SET google_subject = $1, updated_at = now()
WHERE id = $2 AND lower(email) = lower($3) AND deleted_at IS NULL
  AND email_verified_at IS NOT NULL AND google_subject IS NULL
  AND NOT must_change_password
RETURNING id;
```

Sign-in requires that exact subject, the same verified email, Google authority over the address (Gmail or Google Workspace) and an active officer, ops or admin membership in a live workspace. Sign-in never creates an account or links by email. Complete temporary password changes using password sign-in first. To disable a binding, clear that user’s `google_subject` and revoke existing sessions separately.

1. Field posts to `/v1/farm/login/google/challenge` for a single-use nonce bound to a five-minute Secure, HttpOnly, SameSite=Strict cookie.
2. The official GIS button passes that nonce to Google. Its JavaScript callback posts `{"credential":"<ID token>"}` to `/v1/farm/login/google`. The API verifies the signed ID token and issues the usual Field bearer session.
3. Every exchange consumes the challenge. Retry with a fresh challenge. Disabled endpoints return `404`. Invalid credentials or ineligible accounts return `401`. If Google’s keys are unavailable the API returns `503` and password sign-in remains available.

## Optional SMS

The API disables SMS when all four variables are absent. To enable it, provide `FARM_SMS_TWILIO_SID`, `FARM_SMS_TWILIO_TOKEN`, `FARM_SMS_FROM` and a separate random 32-byte key encoded as 64 hexadecimal characters in `FARM_SMS_HMAC_KEY`. Partial configuration stops startup. Keep credentials server-side. Set `VITE_FARM_SMS=on` at Field build time to show the SMS sign-in form. Confirm sender eligibility and consent for the intended recipients before enabling live delivery.

`POST /v1/farm/login/otp` accepts `{phone}`. It returns 204 for eligible, unknown and throttled numbers. Delivery is asynchronous. Only a live farmer account with a matching registered phone, no staff access and a completed first password change qualifies. Demo registrations are excluded.

`POST /v1/farm/login/otp/verify` accepts `{phone, code}`. The code is six digits including any leading zeroes. Success returns the standard farmer session. Incorrect, spent and expired codes return 401. Both routes apply public sign-in IP limits. A phone can receive at most one code per minute and three per 15-minute window. Five guesses per window are allowed across resends. Codes expire after five minutes, become invalid after a password reset and are stored only as keyed digests. Rotating the key invalidates pending codes and prevents pending reminders reaching an unverified destination.

### Privacy and voucher reminders

Under `/v1/workspace/{workspace}/farm`, `GET /privacy` returns the current notice and the caller’s choices. Revision zero means no notice has been published. Farm admins publish a new version with `PUT /privacy`, supplying `expected_revision`, `text_en`, `text_sw` and optionally both `reminder_en` and `reminder_sw`. Publish only approved generic text. Members record or withdraw their own choice through `PUT /privacy/choice` with `revision`, `accepted` and `sms`. A stale revision requires a refresh. Each new version requires fresh consent.

Survey issuance queues a generic reminder only for an eligible phone-only farmer with current acceptance and explicit SMS permission. Shared numbers, demo workspaces and held households are excluded. The job stores a voucher ID, a keyed recipient digest and the consent record ID. Delivery rechecks the current consent, recipient, membership and voucher. Legacy jobs lacking a matching consent ID cannot send. A provider retry may repeat a reminder. No voucher code is inserted and no additional voucher is issued.

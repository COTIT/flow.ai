# Nav prefs

The Office sidebar's pinned pages and recent pages, stored per user and per workspace so they follow the user across machines. Bearer token; any active member; each caller reads and writes only their own row. Outsider, unknown or malformed workspace: 404. Inactive member: 403. No token: 401.

An href is an in-app path: `^/[a-z0-9/_-]{0,80}$`, and it may not start with `//` (a protocol-relative URL would leave the app).

## GET /v1/workspace/{workspace}/me/nav

200, also before the first write (empty lists):

```json
{ "data": { "pins": ["/orders", "/stock"], "recent": ["/invoices", "/orders"] } }
```

- `pins`: at most 3, in the caller's order.
- `recent`: at most 8, newest first, no duplicates.

## PUT /v1/workspace/{workspace}/me/nav/pins

Body `{ "pins": ["/orders", "/stock"] }` replaces every pin (send `[]` to clear). Recent pages stay. 200 with the prefs.

422 (`errors` keyed by field):

| Case | Field | Message |
|---|---|---|
| missing | `pins` | The pins field is required. |
| not a list | `pins` | The pins must be an array. |
| more than 3 | `pins` | The pins may not have more than 3 items. |
| bad path or not a string | `pins.N` | The pins.N format is invalid. |
| repeat of an earlier pin | `pins.N` | The pins.N field has a duplicate value. |

## POST /v1/workspace/{workspace}/me/nav/visits

Body `{ "href": "/orders" }`. One SQL upsert puts `href` first, removes its older copy and keeps the 8 newest. 200 with the prefs.

422: `href` missing (`The href field is required.`) or bad (`The href format is invalid.`).

Storage: `user_nav_prefs` (primary key `workspace_id, user_id`; `CHECK cardinality(pins) <= 3`, `cardinality(recent) <= 8`), migration `20261207020000_nav_prefs`.

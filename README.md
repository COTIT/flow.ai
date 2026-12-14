# Sayla

[![CI](https://github.com/COTIT/sayla/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/COTIT/sayla/actions/workflows/ci.yml)

Sayla connects field operations, inventory, sales and accounting. Teams can follow a harvest from the farmer’s passbook to a warehouse, a shop order and the resulting payment. Each app uses the same Rust API and PostgreSQL database.

[Local setup](#local-setup) · [Development guide](docs/development.md) · [API reference](apps/api/openapi.json) · [Release workflow](#releases)

## Applications

| App | What people do | Local port |
| --- | --- | ---: |
| [Flow](apps/flow) | Ask questions by voice or text and review proposed actions before approval. | 3005 |
| [Office](apps/office) | Manage products, stock, orders, invoices and accounts. | 3001 |
| [Field](apps/field) | Register farmers, record harvests, verify surveys and reconcile voucher payments. | 3002 |
| [Till](apps/till) | Record counter sales and cash payouts. | 3003 |
| [Shop](apps/shop) | Browse products, check batch details and place orders. | 3000 |
| [Landing](apps/landing) | Explore Sayla in English, Dutch or Kiswahili. | 3004 |
| [API](apps/api) | Enforce permissions and business rules, store records and process background jobs. | 8080 |

## Local setup

Use Node.js 22 or newer and pnpm 9.15.3. The API requires stable Rust and PostgreSQL 18.

```sh
git clone https://github.com/COTIT/sayla.git
cd sayla
corepack enable
pnpm install --frozen-lockfile
```

Follow the [API setup guide](apps/api/README.md#run-locally) to configure a development database and start the backend. Check `http://localhost:8080/healthz` before starting a client.

For example, start Field in a second terminal from the repository root. Copy the example only on first setup.

```sh
cp -n apps/field/.env.example apps/field/.env.local
pnpm --filter @verzo/field dev
```

Open [Field on localhost](http://localhost:3002). Other apps have their own environment settings. Use development data and keep credentials out of Git. The existing `@verzo/*` package names remain valid.

## Working across apps

- **API changes** — Update the [OpenAPI contract and TypeScript client](docs/development.md#typed-api-calls-openapi-bridge) together. Review the [assistant policy](docs/development.md#flow-assistant-and-office-secure-forms) when routes or permissions change.
- **Shared code** — Reuse [UI components](packages/ui), [translations](packages/i18n) and the [API client](packages/api-client). Run `pnpm dev` to start the workspace or filter by package.
- **Verification** — Run `pnpm lint`, `pnpm typecheck`, `pnpm test` and `pnpm build`. See [API validation](apps/api/README.md#local-validation) and [browser tests](docs/development.md#end-to-end-tests-playwright) for database and Playwright setup.

## Releases

Deploy a passing main commit only after both image jobs publish. Verify [staging](deploy/staging/README.md) before promoting the same commit to [production](deploy/production/README.md). The [development guide](docs/development.md#ci-runners-and-cost) covers CI, image checks and rollback references.

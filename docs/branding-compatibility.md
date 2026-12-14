# Sayla compatibility register

Run `node scripts/check-branding.mjs` from the repository root. The guard checks tracked sources, filenames and the Git blob of the applied integrations migration.

* ERPNext uses the existing unique field `verzo_correlation_id` for lookup, insert and retry reconciliation. Preserve this customer-owned key in the provider, fixtures, contract documentation and setup instructions. Do not add a second key.
* The original comment in the November 19 integrations migration is covered by its SQLx checksum. Never edit the applied migration.
* Previous Rust log targets remain accepted in the API entry point. Use the current crate target for new deployments. All repository commands and health checks use the new binary. External host scripts invoking the executable directly must be checked before rollout.
* The integration sandbox notes and seed fixtures reference existing account names, certificate files, databases, container names and local credential paths. Keep external identifiers intact. Preserve browser storage, hostnames, cryptographic domains and provider identifiers.
* Brand rejection tests deliberately match the previous name. Dutch words for requests and sent messages are ordinary language.

No production database changes are needed. Keep the previous deployment images. Rehearse the existing deployment rollback on staging before releasing. Revert the Flow persistence opt-in to disable saved reads.

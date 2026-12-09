# EasyPost runbook (fulfillment and on-call)

How Sayla keeps parcel statuses fresh, what each warning means, and what to do when EasyPost or its webhooks fail.

Status: written against the approved plan and the Wave 0 contract (`apps/api/docs/api/shipping.md`). The adapter, label flow and tracking jobs land in Wave 1. Check this page again once they ship; anything marked **unverified** has not been seen working yet.

Setup (keys, webhook URL, provider switch): "Turning on EasyPost" in `deploy/staging/README.md` and `deploy/production/README.md`.

EasyPost status page: https://www.easypoststatus.com/

## How a status reaches Sayla: four layers

Think of a parcel status like post arriving at a house. EasyPost rings the bell (webhook). If nobody hears the bell, someone still checks the mailbox on a schedule (sweep). Someone else checks the bell works every hour (health check). And the window shows when the mailbox was last checked (updated X ago).

1. **Push (webhook).** EasyPost calls Sayla when a tracker changes. Sayla checks the signature with that workspace's secret, stores the event id, queues a job and answers at once (EasyPost waits at most 7 s). The job then asks EasyPost for the tracker itself and never trusts the webhook body. Duplicates and out-of-order calls are expected and harmless: an older update never overwrites a newer one, and each scan is stored once.
2. **Pull (sweep).** A scheduled job re-checks every parcel that is not finished, at a pace set by its status:

   | Status | Checked every |
   |---|---|
   | out_for_delivery | 1 h |
   | in_transit | 4 h |
   | pre_transit / unknown | 12 h |
   | exception (delayed, delivery_exception, …) | 2 h |
   | no webhook for 6 h | next sweep |

   Finished statuses (delivered, return_to_sender, failure, cancelled) get one confirming check, then polling stops. Calls stay under 2 per second per workspace (EasyPost's list limit is 5 per second). On 429 or 5xx the sweep retries reads only, with growing waits, at most 3 times, then waits for the next sweep.
3. **Webhook health (hourly).** Connecting EasyPost registers the webhook. Every hour Sayla reads the workspace's webhook from EasyPost. If EasyPost disabled it, Sayla re-enables it and raises an attention item. If no webhook has arrived for 24 h while parcels are moving, Sayla raises an attention item and the sweep checks those parcels every run.
4. **You can see staleness.** Every label shows "updated X ago" and a **Refresh now** button (operation `shipments_refresh_tracking`: one read; pressed again too soon it answers 429 with `Retry-After`, so wait the time shown). Problems appear in the Sayla Office attention list and in Flow's attention panel.

## Attention items

| Item (kind) | What it means | What to do |
|---|---|---|
| Parcel not updated for 24 h (`shipping.stale`) | No new status from the carrier for a day, and the parcel is not delivered. | Press **Refresh now**. If still old, look the tracking code up on the carrier's site. Contact the customer if the promised date is at risk. |
| Tracker exception (`shipping.exception`): delayed | The carrier reports a delay. | Check the new date on the timeline. Tell the customer if it breaks the promised speed. |
| `shipping.exception`: delivery_exception | The carrier could not deliver (address, access, customer away). | Read the carrier message on the timeline. Confirm the address with the customer, then arrange redelivery with the carrier. |
| `shipping.exception`: lost or damaged | The carrier reports the parcel lost or damaged. | Open a claim with the carrier. Decide with the team on a replacement or refund. |
| `shipping.exception`: return_to_sender | The parcel is coming back. | Contact the customer. Book the return in when it arrives. |
| `shipping.exception`: failure | The carrier gave up on the shipment. | Read the carrier message. Contact the carrier, then the customer. |
| Webhook disabled (`shipping.webhook`) | EasyPost stopped calling Sayla, usually after repeated failed calls. Sayla has already tried to re-enable it. | Follow "Webhook disabled: recovery" below. |
| No webhook calls for 24 h (`shipping.webhook`) | Parcels are moving but EasyPost has sent nothing for a day. | Check https://www.easypoststatus.com/. If EasyPost is fine, follow "Webhook disabled: recovery". The sweep keeps statuses moving meanwhile. |

## Webhook disabled: recovery

The sweep keeps updating statuses while the webhook is off, so nothing is lost. Updates are only slower.

1. Wait for the hourly health job, or check the shipping settings page in Sayla Office: it shows the webhook health. The job re-enables a disabled webhook by itself (EasyPost `PATCH /webhooks/:id`).
2. If it keeps getting disabled, Sayla's endpoint is failing. On-call checks:
   - the API is up and `https://<api host>/v1/shipping/webhooks/easypost/<workspace id>` answers over HTTPS with a valid public certificate;
   - nothing blocks EasyPost's calls (EasyPost has no fixed IPs, so an IP allowlist blocks it; on staging leave `STAGING_IP_ALLOWLIST` empty);
   - API logs for errors on that route.
3. After the fix, re-save the EasyPost key in Sayla Office shipping settings. Saving the key queues the health job, which registers or re-enables the webhook. (Unverified: whether re-saving the same key re-registers a webhook that still exists.)
4. Press **Refresh now** on any label that matters today.

Whether EasyPost replays events that failed while disabled is an open question (below). Assume it does not: the sweep catches up.

## EasyPost outage

1. Check https://www.easypoststatus.com/.
2. **Buying labels:** a buy that fails shows a readable message. Sayla never retries a buy by itself. Wait, then try again (see "Buy again" below).
3. **Tracking:** the sweep backs off on errors and catches up on its own after the outage. Statuses look old meanwhile; the "not updated for 24 h" item may appear for many parcels at once.
4. After the outage, press **Refresh now** on urgent parcels. Nothing else to do.

How carriers behave during an EasyPost outage is not documented (open question).

## "Buy again" and double postage

Buying a label costs money, so Sayla never retries a buy by itself.

- If a buy times out or EasyPost answers with a server error, Sayla asks EasyPost whether that shipment already has postage.
- Postage found: Sayla stores the label and posts the shipment, as if the buy had answered.
- No postage: the screen offers **Buy again**.

So pressing **Buy again** never buys a second label for the same shipment. If you think a parcel has two labels, void the one you do not use from the order's ship panel.

## Open questions to confirm with EasyPost

Not in the public docs. Ask the account manager or support before go-live. All **unverified**.

- numeric limits for create, buy and retrieve endpoints, and whether limits are per key or per account
- rate-limit response headers / `Retry-After`
- webhook retry schedule and the auto-disable threshold
- Events API retention, and whether failed deliveries can be replayed
- which HMAC scheme (v1 or v2) new webhooks use, and the exact string-to-sign
- max `page_size`
- rate (quote) expiry
- carrier outage behaviour

## Sources

EasyPost docs: [webhooks guide](https://docs.easypost.com/guides/webhooks-guide), [events](https://docs.easypost.com/docs/events), [trackers](https://docs.easypost.com/docs/trackers), [tracking guide](https://docs.easypost.com/guides/tracking-guide), [rate limiting guide](https://docs.easypost.com/guides/rate-limiting-guide).

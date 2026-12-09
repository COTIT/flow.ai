//! Per-workspace provider call budget: token bucket (≤ 2 req/s, under EasyPost's 5 rps list
//! limit) and GET-only retry on `Unavailable` (429 / 5xx) with exponential backoff, jitter and
//! `Retry-After`, at most 3 tries. POSTs (buy, create webhook) take a token but never retry.

use std::{
    collections::HashMap,
    future::Future,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use uuid::Uuid;

use super::Error;

/// Bucket and retry knobs.
#[derive(Clone, Copy, Debug)]
pub struct Policy {
    /// Tokens added per second.
    pub rate: f64,
    /// Most tokens held (calls allowed back to back).
    pub burst: f64,
    /// First retry delay before jitter.
    pub base: Duration,
    /// Longest single wait, `Retry-After` included.
    pub cap: Duration,
    /// Calls per GET, first included.
    pub tries: u32,
}

/// Production policy: 2 req/s per workspace, 3 tries, 0.5 s → 1 s backoff, 30 s cap.
pub const POLICY: Policy = Policy {
    rate: 2.0,
    burst: 2.0,
    base: Duration::from_millis(500),
    cap: Duration::from_secs(30),
    tries: 3,
};

/// Tokens left (negative = calls already queued) as of `at`.
#[derive(Debug)]
struct Bucket {
    tokens: f64,
    at: Instant,
}

impl Bucket {
    fn full(now: Instant, p: &Policy) -> Self {
        Self {
            tokens: p.burst,
            at: now,
        }
    }

    /// Take one token at `now`; returns how long the caller waits before its call.
    fn take(&mut self, now: Instant, p: &Policy) -> Duration {
        let refill = now.saturating_duration_since(self.at).as_secs_f64() * p.rate;
        self.tokens = (self.tokens + refill).min(p.burst) - 1.0;
        self.at = now.max(self.at);
        if self.tokens >= 0.0 {
            Duration::ZERO
        } else {
            // Negative tokens = callers queued ahead; this one waits for its own refill.
            Duration::from_secs_f64(-self.tokens / p.rate)
        }
    }
}

// shortcut: bucket per process; N API instances → N×2 rps (fine under 5 up to 2 instances),
// move to a Postgres-backed bucket when we run more.
static BUCKETS: LazyLock<Mutex<HashMap<Uuid, Bucket>>> = LazyLock::new(Mutex::default);

/// Wait for `ws`'s next call slot under `p`.
async fn acquire_with(p: &Policy, ws: Uuid) {
    let wait = {
        let now = Instant::now();
        let mut all = BUCKETS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        all.entry(ws)
            .or_insert_with(|| Bucket::full(now, p))
            .take(now, p)
    };
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
}

/// Wait for `ws`'s next provider call slot. Every provider call of a workspace takes one.
pub async fn acquire(ws: Uuid) {
    acquire_with(&POLICY, ws).await;
}

/// Delay before retry number `retry` (0 = first retry): `Retry-After` when sent, else
/// `base·2^retry` halved plus a random half (`jitter` in 0..1); never above `cap`.
fn backoff(p: &Policy, retry: u32, retry_after: Option<u64>, jitter: f64) -> Duration {
    if let Some(secs) = retry_after {
        return Duration::from_secs(secs).min(p.cap);
    }
    let exp = p.base.saturating_mul(2u32.saturating_pow(retry)).min(p.cap);
    (exp / 2 + exp.mul_f64(jitter.clamp(0.0, 1.0) / 2.0)).min(p.cap)
}

/// Uniform 0..1 from the OS; 0.5 if the RNG fails (still a valid delay).
fn jitter() -> f64 {
    let mut b = [0u8; 4];
    match getrandom::fill(&mut b) {
        Ok(()) => f64::from(u32::from_le_bytes(b)) / (f64::from(u32::MAX) + 1.0),
        Err(_) => 0.5,
    }
}

/// A GET under `p`: one token per try, retried only on `Unavailable`.
pub async fn get_with<T, F, Fut>(p: &Policy, ws: Uuid, mut call: F) -> Result<T, Error>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, Error>>,
{
    let mut retry = 0;
    loop {
        acquire_with(p, ws).await;
        match call().await {
            Err(Error::Unavailable { retry_after, .. }) if retry + 1 < p.tries => {
                tokio::time::sleep(backoff(p, retry, retry_after, jitter())).await;
                retry += 1;
            }
            other => return other,
        }
    }
}

/// A provider GET for `ws` (tracker, webhook list): bucketed, retried per [`POLICY`].
pub async fn get<T, F, Fut>(ws: Uuid, call: F) -> Result<T, Error>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, Error>>,
{
    get_with(&POLICY, ws, call).await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn unavailable(retry_after: Option<u64>) -> Error {
        Error::Unavailable {
            message: "429".into(),
            retry_after,
        }
    }

    #[test]
    fn bucket_allows_a_burst_of_two_then_spaces_calls_half_a_second_apart() {
        let t0 = Instant::now();
        let mut b = Bucket::full(t0, &POLICY);
        assert_eq!(b.take(t0, &POLICY), Duration::ZERO);
        assert_eq!(b.take(t0, &POLICY), Duration::ZERO);
        assert_eq!(b.take(t0, &POLICY), MS(500));
        // A fourth caller queues behind the third.
        assert_eq!(b.take(t0, &POLICY), MS(1000));
        // 2 s later the queue drained and one token is back.
        assert_eq!(b.take(t0 + MS(2000), &POLICY), Duration::ZERO);
    }

    #[test]
    fn bucket_never_holds_more_than_its_burst() {
        let t0 = Instant::now();
        let mut b = Bucket::full(t0, &POLICY);
        let later = t0 + Duration::from_secs(60);
        assert_eq!(b.take(later, &POLICY), Duration::ZERO);
        assert_eq!(b.take(later, &POLICY), Duration::ZERO);
        assert_eq!(b.take(later, &POLICY), MS(500));
    }

    #[test]
    fn backoff_doubles_with_jitter_and_retry_after_wins_up_to_the_cap() {
        assert_eq!(backoff(&POLICY, 0, None, 0.0), MS(250));
        assert!(backoff(&POLICY, 0, None, 0.999_999) > MS(499));
        assert!(backoff(&POLICY, 0, None, 0.999_999) <= MS(500));
        assert_eq!(backoff(&POLICY, 1, None, 0.0), MS(500));
        assert_eq!(backoff(&POLICY, 20, None, 0.0), POLICY.cap / 2);
        assert!(backoff(&POLICY, 20, None, 0.999_999) <= POLICY.cap);
        assert_eq!(backoff(&POLICY, 0, Some(7), 0.0), Duration::from_secs(7));
        assert_eq!(backoff(&POLICY, 0, Some(3600), 0.0), POLICY.cap);
        let j = jitter();
        assert!((0.0..1.0).contains(&j));
    }

    fn quick() -> Policy {
        Policy {
            rate: 1000.0,
            burst: 1000.0,
            base: MS(1),
            cap: MS(5),
            tries: 3,
        }
    }

    #[tokio::test]
    async fn a_429_storm_gets_three_tries_then_gives_up() {
        let calls = AtomicU32::new(0);
        let got: Result<(), _> = get_with(&quick(), Uuid::now_v7(), || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(unavailable(Some(0)))
        })
        .await;
        assert!(matches!(got, Err(Error::Unavailable { .. })));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn refused_and_not_found_are_never_retried_and_success_stops_retrying() {
        for err in [Error::Refused("no".into()), Error::NotFound] {
            let calls = AtomicU32::new(0);
            let got: Result<(), _> = get_with(&quick(), Uuid::now_v7(), || {
                calls.fetch_add(1, Ordering::SeqCst);
                let e = err.clone();
                async move { Err(e) }
            })
            .await;
            assert_eq!(got, Err(err));
            assert_eq!(calls.load(Ordering::SeqCst), 1);
        }
        let calls = AtomicU32::new(0);
        let got = get_with(&quick(), Uuid::now_v7(), || async {
            match calls.fetch_add(1, Ordering::SeqCst) {
                0 => Err(unavailable(None)),
                n => Ok(n),
            }
        })
        .await;
        assert_eq!(got, Ok(1));
    }

    #[tokio::test]
    async fn retries_wait_their_backoff_and_take_bucket_tokens() {
        // Bucket of 1 token at 10/s: three tries need two refills (≥ 200 ms), plus backoff.
        let p = Policy {
            rate: 10.0,
            burst: 1.0,
            base: MS(1),
            cap: MS(5),
            tries: 3,
        };
        let started = Instant::now();
        let _: Result<(), _> =
            get_with(&p, Uuid::now_v7(), || async { Err(unavailable(None)) }).await;
        assert!(started.elapsed() >= MS(195), "{:?}", started.elapsed());
    }
}

//! Simulator: creates orders like the student app would and drives the same core functions as the cashier
//! app for the counter part, with a simulated clock and data_source "simulator".
//!
//! cargo run --bin simulate -- --scenario a|b [--days 5] [--per-day 120] [--start YYYY-MM-DD] [--seed N]
//! cargo run --bin simulate -- --reset
use cashier_lib::{
    error::CoreError,
    service::{ScanOutcome, CODE_ALPHABET},
    Core,
};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use rand::{rngs::StdRng, Rng, SeedableRng};
use serde_json::{json, Map};
use sqlx::Row;
use uuid::Uuid;

const SIM_STUDENTS: i64 = 60;

/// Behaviour of a scenario. Ranges are seconds, `_p` are probabilities.
struct Params {
    wallet_p: f64,
    /// The barcode cannot be read (low brightness, cracked screen): the operator types the code.
    scan_fail_p: f64,
    /// The scanner reads a truncated code (invalid_format).
    garble_p: f64,
    /// The operator mistypes the code (order_not_found).
    typo_p: f64,
    /// The student shows an old order: expired or already redeemed.
    stale_p: f64,
    /// ...and walks away instead of looking for the right one (the attention is closed by the 60 s rule).
    stale_leave_p: f64,
    cancel_p: f64,
    no_cash_p: f64,
    retry: (f64, f64),
    read_wait: (f64, f64),
    typing: (f64, f64),
    cash: (f64, f64),
    hiccup_p: f64,
    hiccup: (f64, f64),
}

/// The one counter of the simulation (the core keeps one open attention per operator).
const OPERATOR: &str = "sim-caja-1";

fn params(scenario: &str) -> Params {
    if scenario == "A" {
        // "Van bien": mostly prepaid wallet, barcodes scan at once, short times.
        Params {
            wallet_p: 0.85,
            scan_fail_p: 0.06,
            garble_p: 0.01,
            typo_p: 0.03,
            stale_p: 0.01,
            stale_leave_p: 0.3,
            cancel_p: 0.01,
            no_cash_p: 0.02,
            retry: (3.0, 6.0),
            read_wait: (3.0, 5.0),
            typing: (6.0, 12.0),
            cash: (10.0, 20.0),
            hiccup_p: 0.15,
            hiccup: (5.0, 12.0),
        }
    } else {
        // "Van mal": unreadable barcodes -> slow manual typing, cash-heavy (counting change), old orders, students leave.
        Params {
            wallet_p: 0.3,
            scan_fail_p: 0.35,
            garble_p: 0.08,
            typo_p: 0.12,
            stale_p: 0.08,
            stale_leave_p: 0.3,
            cancel_p: 0.05,
            no_cash_p: 0.08,
            retry: (8.0, 20.0),
            read_wait: (4.0, 8.0),
            typing: (12.0, 25.0),
            cash: (25.0, 40.0),
            hiccup_p: 0.2,
            hiccup: (10.0, 25.0),
        }
    }
}

struct Args {
    scenario: Option<String>,
    days: usize,
    per_day: usize,
    start: Option<NaiveDate>,
    seed: u64,
    reset: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        scenario: None,
        days: 5,
        per_day: 120,
        start: None,
        seed: 42,
        reset: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("missing value for {name}"));
        match flag.as_str() {
            "--reset" => a.reset = true,
            "--scenario" => {
                let v = value("--scenario")?.to_uppercase();
                if v != "A" && v != "B" {
                    return Err("--scenario must be a or b".into());
                }
                a.scenario = Some(v);
            }
            "--days" => {
                a.days = value("--days")?
                    .parse()
                    .map_err(|e| format!("--days: {e}"))?
            }
            "--per-day" => {
                a.per_day = value("--per-day")?
                    .parse()
                    .map_err(|e| format!("--per-day: {e}"))?
            }
            "--seed" => {
                a.seed = value("--seed")?
                    .parse()
                    .map_err(|e| format!("--seed: {e}"))?
            }
            "--start" => {
                a.start = Some(
                    value("--start")?
                        .parse()
                        .map_err(|e| format!("--start: {e}"))?,
                )
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if a.scenario.is_none() && !a.reset {
        return Err("usage: simulate --scenario a|b [--days 5] [--per-day 120] [--start YYYY-MM-DD] [--seed N] | --reset".into());
    }
    Ok(a)
}

#[tokio::main]
async fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = run(args).await {
        eprintln!("simulate failed: {e}");
        std::process::exit(1);
    }
}

async fn run(args: Args) -> Result<(), CoreError> {
    if args.reset {
        let core = Core::connect("simulator", Map::new()).await?;
        reset(&core).await?;
        core.emitter.shutdown().await;
    }
    let Some(scenario) = args.scenario.clone() else {
        return Ok(());
    };
    let mut extra = Map::new();
    extra.insert("scenario".into(), json!(scenario));
    let core = Core::connect("simulator", extra).await?;
    simulate(&core, &scenario, &args).await?;
    core.emitter.shutdown().await;
    summary(&core, &scenario, &args).await
}

/// Deletes only simulator data: its events, orders (also of sim students), movements, wallets and students.
async fn reset(core: &Core) -> Result<(), CoreError> {
    let mut tx = core.pool().begin().await?;
    let sim = "(SELECT id FROM students WHERE email LIKE 'sim-%@campus.edu')";
    for q in [
        "DELETE FROM analytics_events WHERE data_source = 'simulator'".to_string(),
        format!("DELETE FROM wallet_movements WHERE student_id IN {sim} OR order_id IN (SELECT id FROM orders WHERE data_source = 'simulator')"),
        format!("DELETE FROM orders WHERE data_source = 'simulator' OR student_id IN {sim}"),
        format!("DELETE FROM wallets WHERE student_id IN {sim}"),
        format!("DELETE FROM sessions WHERE student_id IN {sim}"),
        "DELETE FROM students WHERE email LIKE 'sim-%@campus.edu'".to_string(),
    ] {
        let n = sqlx::query(&q).execute(&mut *tx).await?.rows_affected();
        println!("reset: {n:>6} rows <- {}", q.split(" WHERE").next().unwrap_or(&q));
    }
    tx.commit().await?;
    Ok(())
}

async fn ensure_students(core: &Core) -> Result<Vec<Uuid>, CoreError> {
    sqlx::query(
        "INSERT INTO students (dni, legajo, full_name, email, password_hash)
         SELECT (90000000 + n)::text, 'SIM-' || lpad(n::text, 4, '0'), 'Simulado ' || n, 'sim-' || n || '@campus.edu', crypt('campus123', gen_salt('bf'))
         FROM generate_series(1, $1::int) n ON CONFLICT DO NOTHING",
    )
    .bind(SIM_STUDENTS)
    .execute(core.pool())
    .await?;
    // Plenty of balance: the simulated students never run out of money.
    sqlx::query(
        "INSERT INTO wallets (student_id, balance_cents)
         SELECT id, 10000000000 FROM students WHERE email LIKE 'sim-%@campus.edu' ON CONFLICT DO NOTHING",
    )
    .execute(core.pool())
    .await?;
    let rows =
        sqlx::query("SELECT id FROM students WHERE email LIKE 'sim-%@campus.edu' ORDER BY dni")
            .fetch_all(core.pool())
            .await?;
    Ok(rows.iter().map(|r| r.get("id")).collect())
}

/// Creates an order the way the student app does (S8): a wallet order debits the wallet atomically and
/// records a `purchase` movement in the same transaction; a cash order only inserts the order.
async fn create_order(
    core: &Core,
    rng: &mut StdRng,
    student: Uuid,
    wallet: bool,
    created_at: DateTime<Utc>,
    valid_until: DateTime<Utc>,
) -> Result<String, CoreError> {
    let price = core.meal_price().await?;
    let mut tx = core.pool().begin().await?;
    let balance_after: Option<i64> =
        if wallet {
            let after = sqlx::query_scalar(
                "UPDATE wallets SET balance_cents = balance_cents - $2, updated_at = $3
             WHERE student_id = $1 AND balance_cents >= $2 RETURNING balance_cents",
            )
            .bind(student)
            .bind(price)
            .bind(created_at)
            .fetch_optional(&mut *tx)
            .await?;
            Some(after.ok_or_else(|| {
                CoreError::InvalidInput("simulated student has no balance".into())
            })?)
        } else {
            None
        };
    let alphabet = CODE_ALPHABET.as_bytes();
    let (order_id, code) = loop {
        let tail: String = (0..6)
            .map(|_| alphabet[rng.random_range(0..alphabet.len())] as char)
            .collect();
        let code = format!("SC-{tail}");
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO orders (code, student_id, payment_method, amount_cents, status, data_source, created_at, valid_until)
             VALUES ($1, $2, $3, $4, $5, 'simulator', $6, $7) ON CONFLICT (code) DO NOTHING RETURNING id",
        )
        .bind(&code)
        .bind(student)
        .bind(if wallet { "wallet" } else { "cash" })
        .bind(price)
        .bind(if wallet { "paid" } else { "pending_cash" })
        .bind(created_at)
        .bind(valid_until)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(id) = id {
            break (id, code);
        }
    };
    if let Some(after) = balance_after {
        sqlx::query(
            "INSERT INTO wallet_movements (student_id, kind, amount_cents, balance_after_cents, order_id, created_at)
             VALUES ($1, 'purchase', $2, $3, $4, $5)",
        )
        .bind(student)
        .bind(-price)
        .bind(after)
        .bind(order_id)
        .bind(created_at)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(code)
}

#[derive(Default)]
struct Stats {
    services: usize,
    completed: usize,
    cancelled: usize,
    durations_ms: Vec<i64>,
}

enum Outcome {
    Completed,
    Cancelled,
}

fn secs(rng: &mut StdRng, (a, b): (f64, f64)) -> Duration {
    Duration::milliseconds((rng.random_range(a..b) * 1000.0) as i64)
}

/// A code that is valid in shape but (almost certainly) belongs to no order: the operator mistyped it.
fn typo(code: &str) -> String {
    let mut chars: Vec<char> = code.chars().collect();
    let last = chars.len() - 1;
    chars[last] = if chars[last] == 'Z' { 'Y' } else { 'Z' };
    chars.into_iter().collect()
}

/// The student walks away after failed attempts: nobody scans anymore, so once 60 s have passed since the last
/// attempt the core closes the attention (`service_cancelled(identification_failed)`).
fn abandon(core: &Core, t: &mut DateTime<Utc>) -> Outcome {
    *t += Duration::seconds(61);
    core.expire_stale(*t);
    Outcome::Cancelled
}

/// One attention at the counter, driving the core with the simulated clock `t`. The first attempt is the
/// student's arrival at the scanner. `stale` is an old order the student may show first (expired or redeemed).
async fn serve(
    core: &Core,
    rng: &mut StdRng,
    p: &Params,
    code: &str,
    stale: Option<&str>,
    t: &mut DateTime<Utc>,
) -> Result<Outcome, CoreError> {
    let mut showing_stale = stale.is_some();
    let mut manual = false;
    // Time until the next attempt: none for the first one (the student arrives and passes the code).
    let mut gap = Duration::zero();
    let mut cash_svc = None;
    for _ in 0..5 {
        let shown = if showing_stale {
            stale.unwrap_or(code)
        } else {
            code
        };
        *t += gap;
        let mut read_failed = false;
        let (raw, method) = if manual {
            (shown.to_string(), "manual")
        } else if rng.random_bool(p.scan_fail_p) {
            // The scanner cannot read the barcode and outputs noise; the operator then types the short code.
            read_failed = true;
            ("?#&%".to_string(), "scan")
        } else if rng.random_bool(p.garble_p) {
            read_failed = true; // truncated read
            (shown[..shown.len() - 2].to_string(), "scan")
        } else {
            (shown.to_string(), "scan")
        };
        let raw = if method == "manual" && rng.random_bool(p.typo_p) {
            typo(&raw)
        } else {
            raw
        };
        match core.scan(OPERATOR, &raw, method, *t).await {
            Ok(ScanOutcome::Delivered { .. }) => return Ok(Outcome::Completed),
            Ok(ScanOutcome::AwaitingCash { service_id, .. }) => {
                cash_svc = Some(service_id);
                break;
            }
            Err(CoreError::Db(e)) => return Err(CoreError::Db(e)),
            Err(_) if showing_stale && raw == shown => {
                // The old order was rejected: the student leaves or looks for the right one.
                if rng.random_bool(p.stale_leave_p) {
                    return Ok(abandon(core, t));
                }
                showing_stale = false;
            }
            Err(_) => {}
        }
        if read_failed {
            // The operator notices the failed read and types the code.
            manual = true;
            gap = secs(rng, p.read_wait) + secs(rng, p.typing);
        } else if manual {
            gap = secs(rng, p.retry) + secs(rng, p.typing);
        } else {
            gap = secs(rng, p.retry);
        }
    }
    let Some(svc) = cash_svc else {
        return Ok(abandon(core, t));
    };
    // Cash order: the operator collects the money and confirms, or the attention ends.
    if rng.random_bool(p.cancel_p) {
        *t += secs(rng, (2.0, 10.0));
        core.cancel_service(svc, "student_left", *t)?;
        return Ok(Outcome::Cancelled);
    }
    *t += secs(rng, p.cash);
    if rng.random_bool(p.no_cash_p) {
        *t += secs(rng, (3.0, 8.0));
        core.cancel_service(svc, "no_cash", *t)?;
        return Ok(Outcome::Cancelled);
    }
    if rng.random_bool(p.hiccup_p) {
        *t += secs(rng, p.hiccup);
    }
    match core.confirm_service(svc, *t).await {
        Ok(_) => Ok(Outcome::Completed),
        Err(_) => {
            core.cancel_service(svc, "operator_cancelled", *t)?;
            Ok(Outcome::Cancelled)
        }
    }
}

/// Triangular distribution over [0, 150] minutes after 12:00 (Argentina) with its peak at 13:00.
fn arrival_offset_secs(rng: &mut StdRng) -> f64 {
    let (a, mode, b) = (0.0_f64, 60.0_f64, 150.0_f64);
    let u: f64 = rng.random();
    let m = if u < (mode - a) / (b - a) {
        a + (u * (b - a) * (mode - a)).sqrt()
    } else {
        b - ((1.0 - u) * (b - a) * (b - mode)).sqrt()
    };
    m * 60.0
}

async fn simulate(core: &Core, scenario: &str, args: &Args) -> Result<(), CoreError> {
    let p = params(scenario);
    let students = ensure_students(core).await?;
    let mut rng = StdRng::seed_from_u64(args.seed);
    let mut day = args.start.unwrap_or_else(|| default_start(scenario));
    let mut stats = Stats::default();
    let mut redeemed: Vec<String> = Vec::new();
    let mut days_done = 0;
    while days_done < args.days {
        if matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
            day = day.succ_opt().unwrap();
            continue;
        }
        // 12:00 in Argentina (UTC-3, no DST) is 15:00 UTC; the day ends (orders expire) at 03:00 UTC of the next day.
        let noon = day.and_hms_opt(15, 0, 0).unwrap().and_utc();
        let valid_until = noon + Duration::hours(12);
        let prev_day_end = noon - Duration::hours(12);
        let mut arrivals: Vec<f64> = (0..args.per_day)
            .map(|_| arrival_offset_secs(&mut rng))
            .collect();
        arrivals.sort_by(f64::total_cmp);
        let mut free_at = noon;
        for offset in arrivals {
            let arrival = noon + Duration::milliseconds((offset * 1000.0) as i64);
            let student = students[rng.random_range(0..students.len())];
            let wallet = rng.random_bool(p.wallet_p);
            // The student created the order a few minutes before arriving.
            let created_at = arrival - secs(&mut rng, (300.0, 3600.0));
            let code =
                create_order(core, &mut rng, student, wallet, created_at, valid_until).await?;
            let stale = if rng.random_bool(p.stale_p) {
                // An old order from the previous day (expired), or one that was already redeemed.
                match redeemed.last() {
                    Some(old) if rng.random_bool(0.4) => Some(old.clone()),
                    _ => {
                        let at = prev_day_end - Duration::hours(2);
                        let old_wallet = rng.random_bool(0.5);
                        Some(
                            create_order(core, &mut rng, student, old_wallet, at, prev_day_end)
                                .await?,
                        )
                    }
                }
            } else {
                None
            };
            let mut t = arrival.max(free_at);
            let start = t;
            stats.services += 1;
            match serve(core, &mut rng, &p, &code, stale.as_deref(), &mut t).await? {
                Outcome::Completed => {
                    stats.completed += 1;
                    stats.durations_ms.push((t - start).num_milliseconds());
                    redeemed.push(code);
                    if redeemed.len() > 50 {
                        redeemed.remove(0);
                    }
                }
                Outcome::Cancelled => stats.cancelled += 1,
            }
            free_at = t;
        }
        println!("{day}: simulated {} customers", args.per_day);
        day = day.succ_opt().unwrap();
        days_done += 1;
    }
    let avg = if stats.durations_ms.is_empty() {
        0.0
    } else {
        stats.durations_ms.iter().sum::<i64>() as f64 / stats.durations_ms.len() as f64 / 1000.0
    };
    println!("scenario {scenario}: {} services, {} completed, {} cancelled, average (in memory) {avg:.1} s", stats.services, stats.completed, stats.cancelled);
    Ok(())
}

fn default_start(scenario: &str) -> NaiveDate {
    let (y, m, d) = if scenario == "A" {
        (2026, 11, 16)
    } else {
        (2026, 11, 23)
    };
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// Reads the result back from the metric views (after analytics were flushed).
async fn summary(core: &Core, scenario: &str, args: &Args) -> Result<(), CoreError> {
    let start = args.start.unwrap_or_else(|| default_start(scenario));
    let m = core
        .metrics_summary(Some("simulator".into()), Utc::now())
        .await?;
    println!("v_metric_daily (simulator, from {start}):");
    for d in m.daily.iter().filter(|d| d.day >= start).rev() {
        println!(
            "  {}  completed={:<4} avg={:>5.1}s p50={:>5.1}s p90={:>5.1}s",
            d.day,
            d.completed_services,
            d.avg_duration_ms as f64 / 1000.0,
            d.p50_duration_ms as f64 / 1000.0,
            d.p90_duration_ms as f64 / 1000.0
        );
    }
    Ok(())
}

//! Simulator: drives the same core functions as the app with a simulated clock and data_source "simulator".
//!
//! cargo run --bin simulate -- --scenario a|b [--days 5] [--per-day 120] [--start YYYY-MM-DD] [--seed N]
//! cargo run --bin simulate -- --reset
use cashier_lib::{error::CoreError, Core};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use rand::{rngs::StdRng, Rng, SeedableRng};
use serde_json::{json, Map};
use sqlx::Row;
use std::collections::HashMap;

const SIM_STUDENTS: i64 = 60;
const POOR_STUDENTS: i64 = 6; // sim-1..sim-6 never have enough balance for a meal

/// Behaviour of a scenario. Ranges are seconds.
struct Params {
    wallet_p: f64,
    scan_fail_p: f64,
    wrong_dni_p: f64,
    poor_p: f64,
    cancel_p: f64,
    restart_cash_p: f64,
    ident: (f64, f64),
    retry: (f64, f64),
    payment: (f64, f64),
    hiccup_p: f64,
    hiccup: (f64, f64),
}

fn params(scenario: &str) -> Params {
    if scenario == "A" {
        // "Van bien": mostly wallet, scans succeed, short times.
        Params {
            wallet_p: 0.8,
            scan_fail_p: 0.06,
            wrong_dni_p: 0.02,
            poor_p: 0.0,
            cancel_p: 0.02,
            restart_cash_p: 0.5,
            ident: (2.0, 6.0),
            retry: (3.0, 6.0),
            payment: (3.0, 8.0),
            hiccup_p: 0.2,
            hiccup: (5.0, 15.0),
        }
    } else {
        // "Van mal": scanner failures, manual retries, insufficient balance, cash-heavy, slow.
        Params {
            wallet_p: 0.35,
            scan_fail_p: 0.4,
            wrong_dni_p: 0.12,
            poor_p: 0.2,
            cancel_p: 0.08,
            restart_cash_p: 0.5,
            ident: (8.0, 20.0),
            retry: (12.0, 30.0),
            payment: (12.0, 32.0),
            hiccup_p: 0.2,
            hiccup: (12.0, 30.0),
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

/// Deletes only simulator data and the simulator students.
async fn reset(core: &Core) -> Result<(), CoreError> {
    let mut tx = core.pool().begin().await?;
    let sim = "(SELECT id FROM students WHERE email LIKE 'sim-%@campus.edu')";
    for q in [
        "DELETE FROM analytics_events WHERE data_source = 'simulator'".to_string(),
        format!("DELETE FROM wallet_movements WHERE student_id IN {sim} OR operation_id IN (SELECT id FROM operations WHERE data_source = 'simulator')"),
        format!("DELETE FROM operations WHERE data_source = 'simulator' OR student_id IN {sim}"),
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

struct SimStudent {
    dni: String,
    poor: bool,
}

async fn ensure_students(core: &Core) -> Result<Vec<SimStudent>, CoreError> {
    sqlx::query(
        "INSERT INTO students (dni, legajo, full_name, email, password_hash)
         SELECT (90000000 + n)::text, 'SIM-' || lpad(n::text, 4, '0'), 'Simulado ' || n, 'sim-' || n || '@campus.edu', crypt('campus123', gen_salt('bf'))
         FROM generate_series(1, $1::int) n ON CONFLICT DO NOTHING",
    )
    .bind(SIM_STUDENTS)
    .execute(core.pool())
    .await?;
    sqlx::query(
        "INSERT INTO wallets (student_id, balance_cents)
         SELECT id, CASE WHEN dni::bigint <= 90000000 + $1 THEN 100000 ELSE 10000000000 END
         FROM students WHERE email LIKE 'sim-%@campus.edu' ON CONFLICT DO NOTHING",
    )
    .bind(POOR_STUDENTS)
    .execute(core.pool())
    .await?;
    let rows =
        sqlx::query("SELECT dni FROM students WHERE email LIKE 'sim-%@campus.edu' ORDER BY dni")
            .fetch_all(core.pool())
            .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let dni: String = r.get("dni");
            let poor = dni.parse::<i64>().unwrap_or(0) <= 90000000 + POOR_STUDENTS;
            SimStudent { dni, poor }
        })
        .collect())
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
    InsufficientBalance,
}

fn secs(rng: &mut StdRng, (a, b): (f64, f64)) -> Duration {
    Duration::milliseconds((rng.random_range(a..b) * 1000.0) as i64)
}

/// Realistic PDF417 string of the new DNI format.
fn pdf417(dni: &str) -> String {
    format!("00{dni}123@SIMULADO@ESTUDIANTE@M@{dni}@A@01/01/2000@01/01/2020@231")
}

/// One attention at the counter, driving the core with the simulated clock `t`.
async fn serve(
    core: &Core,
    rng: &mut StdRng,
    p: &Params,
    student: &SimStudent,
    wallet: bool,
    t: &mut DateTime<Utc>,
) -> Result<Outcome, CoreError> {
    let start = *t;
    let svc = core.start_service("sim-caja-1", if wallet { "wallet" } else { "cash" }, start)?;
    let mut scan = true;
    let mut identified = false;
    for attempt in 0..4 {
        *t += secs(rng, if attempt == 0 { p.ident } else { p.retry });
        let (raw, method) = if scan {
            (
                if rng.random_bool(p.scan_fail_p) {
                    "%&/(garbled)".to_string()
                } else {
                    pdf417(&student.dni)
                },
                "scan",
            )
        } else {
            (
                if rng.random_bool(p.wrong_dni_p) {
                    "70000000".to_string()
                } else {
                    student.dni.clone()
                },
                "manual",
            )
        };
        match core.identify_student(svc, &raw, method, *t).await {
            Ok(_) => {
                identified = true;
                break;
            }
            Err(_) => scan = false, // the operator types the DNI by hand
        }
    }
    if !identified {
        core.cancel_service(svc, "identification_failed", *t + Duration::seconds(2))?;
        *t += Duration::seconds(2);
        return Ok(Outcome::Cancelled);
    }
    if rng.random_bool(p.cancel_p) {
        *t += secs(rng, (2.0, 10.0));
        core.cancel_service(svc, "student_left", *t)?;
        return Ok(Outcome::Cancelled);
    }
    *t += secs(rng, p.payment);
    if rng.random_bool(p.hiccup_p) {
        *t += secs(rng, p.hiccup);
    }
    match core.confirm_payment(svc, false, *t).await {
        Ok(_) => Ok(Outcome::Completed),
        Err(CoreError::InsufficientBalance) => {
            *t += secs(rng, (3.0, 8.0));
            core.cancel_service(svc, "insufficient_balance", *t)?;
            Ok(Outcome::InsufficientBalance)
        }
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
    let rich: Vec<&SimStudent> = students.iter().filter(|s| !s.poor).collect();
    let poor: Vec<&SimStudent> = students.iter().filter(|s| s.poor).collect();
    let mut rng = StdRng::seed_from_u64(args.seed);
    let mut day = args.start.unwrap_or_else(|| default_start(scenario));
    let mut stats = Stats::default();
    let mut last_served: HashMap<String, DateTime<Utc>> = HashMap::new();
    let mut days_done = 0;
    while days_done < args.days {
        if matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
            day = day.succ_opt().unwrap();
            continue;
        }
        // 12:00 in Argentina (UTC-3, no DST) is 15:00 UTC.
        let noon = day.and_hms_opt(15, 0, 0).unwrap().and_utc();
        let mut arrivals: Vec<f64> = (0..args.per_day)
            .map(|_| arrival_offset_secs(&mut rng))
            .collect();
        arrivals.sort_by(f64::total_cmp);
        let mut free_at = noon;
        for offset in arrivals {
            let mut t = (noon + Duration::milliseconds((offset * 1000.0) as i64)).max(free_at);
            let mut wallet = rng.random_bool(p.wallet_p);
            let pool = if wallet && !poor.is_empty() && rng.random_bool(p.poor_p) {
                &poor
            } else {
                &rich
            };
            // Avoid students served within the duplicate window (that is a different, tested flow).
            let student = (0..20)
                .map(|_| pool[rng.random_range(0..pool.len())])
                .find(|s| {
                    last_served
                        .get(&s.dni)
                        .is_none_or(|at| (t - *at).num_seconds() > 150)
                })
                .unwrap_or(pool[0]);
            loop {
                let start = t;
                stats.services += 1;
                match serve(core, &mut rng, &p, student, wallet, &mut t).await? {
                    Outcome::Completed => {
                        stats.completed += 1;
                        stats.durations_ms.push((t - start).num_milliseconds());
                        last_served.insert(student.dni.clone(), t);
                        break;
                    }
                    Outcome::Cancelled => {
                        stats.cancelled += 1;
                        break;
                    }
                    Outcome::InsufficientBalance => {
                        stats.cancelled += 1;
                        // The operator may start again and charge cash.
                        if !wallet || !rng.random_bool(p.restart_cash_p) {
                            break;
                        }
                        wallet = false;
                    }
                }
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

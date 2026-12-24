//! Official MCP Tasks Extension (`io.modelcontextprotocol/tasks`, SEP-2663 / MCP `2026-07-28`).
//!
//! Enables non-blocking asynchronous execution & polling (`tasks/get`, `tasks/update`, `tasks/cancel`)
//! for multi-minute MIPLIB, Pareto, VRP, or Global MINLP solves across both stdio (`kortral --mcp`)
//! and Streamable HTTP (`kortral --mcp-http`) transports, with strict per-tenant isolation and
//! zero external Cargo dependencies (`#![forbid(unsafe_code)]`).

use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const TASKS_EXTENSION_ID: &str = "io.modelcontextprotocol/tasks";
/// Solves whose requested `time_limit_ms` exceeds this threshold automatically become async MCP Tasks
/// when the client advertises `io.modelcontextprotocol/tasks`.
pub const AUTO_TASK_THRESHOLD_MS: f64 = 15_000.0;
pub const DEFAULT_TASK_TTL_MS: u64 = 3_600_000; // 1 hour retention after completion
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskStatus {
    Working,
    InputRequired,
    Completed,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::InputRequired => "input_required",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

struct TaskRecord {
    task_id: String,
    tenant_hash: u64,
    status: TaskStatus,
    status_message: String,
    created_at: String,
    last_updated_at: String,
    ttl_ms: u64,
    poll_interval_ms: u64,
    finished_at_unix_ms: Option<u128>,
    result: Option<Value>,
    error: Option<Value>,
    cancel_flag: Arc<AtomicBool>,
}

/// Thread-safe durable in-memory store for asynchronous MCP tasks.
pub struct TaskManager {
    tasks: Mutex<HashMap<String, TaskRecord>>,
    seq: AtomicU64,
}

static GLOBAL_TASKS: OnceLock<TaskManager> = OnceLock::new();

pub fn global() -> &'static TaskManager {
    GLOBAL_TASKS.get_or_init(TaskManager::new)
}

/// Stable 64-bit FNV-1a hash for multi-tenant isolation (never retains raw bearer tokens).
pub fn tenant_hash(tenant: Option<&str>) -> u64 {
    let Some(s) = tenant else {
        return 0;
    };
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn unix_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_millis()
}

/// Pure safe Rust RFC 3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) with zero external crates.
fn iso8601_utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil-from-days algorithm (exact for all proleptic Gregorian dates).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

impl Default for TaskManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskManager {
    pub fn new() -> Self {
        Self {
            tasks: Mutex::new(HashMap::new()),
            seq: AtomicU64::new(1),
        }
    }

    fn prune_expired(map: &mut HashMap<String, TaskRecord>) {
        let now = unix_now_ms();
        map.retain(|_, rec| {
            rec.finished_at_unix_ms
                .is_none_or(|fin| now.saturating_sub(fin) <= u128::from(rec.ttl_ms))
        });
    }

    /// Durably register a new task (`status: "working"`), launch `work` asynchronously on native
    /// targets, and return the spec-exact `CreateTaskResult` (`resultType: "task"`).
    pub fn spawn_task<F>(
        &'static self,
        tenant: Option<&str>,
        status_message: String,
        poll_interval_ms: u64,
        meta: Value,
        work: F,
    ) -> Value
    where
        F: FnOnce(Arc<AtomicBool>) -> std::result::Result<Value, (i64, String)> + Send + 'static,
    {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        let entropy = mix64(unix_now_ms() as u64 ^ seq.rotate_left(17));
        let task_id = format!("ktask_{entropy:016x}_{seq}");
        let now_iso = iso8601_utc_now();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let th = tenant_hash(tenant);
        let poll_ms = poll_interval_ms.clamp(50, 10_000);

        let rec = TaskRecord {
            task_id: task_id.clone(),
            tenant_hash: th,
            status: TaskStatus::Working,
            status_message: status_message.clone(),
            created_at: now_iso.clone(),
            last_updated_at: now_iso.clone(),
            ttl_ms: DEFAULT_TASK_TTL_MS,
            poll_interval_ms: poll_ms,
            finished_at_unix_ms: None,
            result: None,
            error: None,
            cancel_flag: Arc::clone(&cancel_flag),
        };

        // Per SEP-2663: task MUST be durably findable via `tasks/get` BEFORE returning CreateTaskResult.
        {
            let mut guard = self.tasks.lock().unwrap();
            Self::prune_expired(&mut guard);
            guard.insert(task_id.clone(), rec);
        }

        let tid_worker = task_id.clone();
        let finish = move |outcome: std::result::Result<Value, (i64, String)>| {
            let mut guard = self.tasks.lock().unwrap();
            if let Some(entry) = guard.get_mut(&tid_worker) {
                if entry.status.is_terminal() {
                    return;
                }
                entry.last_updated_at = iso8601_utc_now();
                entry.finished_at_unix_ms = Some(unix_now_ms());
                if entry.cancel_flag.load(Ordering::Acquire) {
                    entry.status = TaskStatus::Cancelled;
                    entry.status_message = "Task cancelled cooperatively.".into();
                } else {
                    match outcome {
                        Ok(val) => {
                            entry.status = TaskStatus::Completed;
                            entry.status_message = "Optimization solve completed.".into();
                            entry.result = Some(val);
                        }
                        Err((code, message)) => {
                            entry.status = TaskStatus::Failed;
                            entry.status_message = message.clone();
                            entry.error = Some(json!({ "code": code, "message": message }));
                        }
                    }
                }
            }
        };

        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = std::thread::Builder::new()
                .name(format!("kortral-task-{seq}"))
                .spawn(move || {
                    let outcome = work(cancel_flag);
                    finish(outcome);
                });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let outcome = work(cancel_flag);
            finish(outcome);
        }

        json!({
            "resultType": "task",
            "taskId": task_id,
            "status": TaskStatus::Working.as_str(),
            "statusMessage": status_message,
            "createdAt": now_iso,
            "lastUpdatedAt": now_iso,
            "ttlMs": DEFAULT_TASK_TTL_MS,
            "pollIntervalMs": poll_ms,
            "_meta": meta
        })
    }

    /// Serve `tasks/get` (SEP-2663 `GetTaskResult`, `resultType: "complete"`).
    pub fn get_task(
        &self,
        task_id: &str,
        tenant: Option<&str>,
        meta: Value,
    ) -> std::result::Result<Value, String> {
        let th = tenant_hash(tenant);
        let mut guard = self.tasks.lock().unwrap();
        Self::prune_expired(&mut guard);
        let Some(rec) = guard.get(task_id).filter(|r| r.tenant_hash == th) else {
            return Err(format!("Unknown taskId: {task_id}"));
        };
        let mut out = json!({
            "resultType": "complete",
            "taskId": rec.task_id,
            "status": rec.status.as_str(),
            "statusMessage": rec.status_message,
            "createdAt": rec.created_at,
            "lastUpdatedAt": rec.last_updated_at,
            "ttlMs": rec.ttl_ms,
            "pollIntervalMs": rec.poll_interval_ms,
            "_meta": meta
        });
        if let Some(map) = out.as_object_mut() {
            if let Some(ref res) = rec.result {
                map.insert("result".into(), res.clone());
            }
            if let Some(ref err) = rec.error {
                map.insert("error".into(), err.clone());
            }
        }
        Ok(out)
    }

    /// Serve `tasks/update` (SEP-2663: acknowledge input responses; ignore unknown/satisfied keys).
    pub fn update_task(
        &self,
        task_id: &str,
        tenant: Option<&str>,
        meta: Value,
    ) -> std::result::Result<Value, String> {
        let th = tenant_hash(tenant);
        let guard = self.tasks.lock().unwrap();
        if guard.get(task_id).filter(|r| r.tenant_hash == th).is_none() {
            return Err(format!("Unknown taskId: {task_id}"));
        }
        Ok(json!({ "resultType": "complete", "_meta": meta }))
    }

    /// Serve `tasks/cancel` (SEP-2663 cooperative cancellation).
    pub fn cancel_task(
        &self,
        task_id: &str,
        tenant: Option<&str>,
        meta: Value,
    ) -> std::result::Result<Value, String> {
        let th = tenant_hash(tenant);
        let mut guard = self.tasks.lock().unwrap();
        let Some(rec) = guard.get_mut(task_id).filter(|r| r.tenant_hash == th) else {
            return Err(format!("Unknown taskId: {task_id}"));
        };
        rec.cancel_flag.store(true, Ordering::Release);
        if !rec.status.is_terminal() {
            rec.status = TaskStatus::Cancelled;
            rec.status_message = "Cancelled by client request.".into();
            rec.last_updated_at = iso8601_utc_now();
            rec.finished_at_unix_ms = Some(unix_now_ms());
        }
        Ok(json!({ "resultType": "complete", "_meta": meta }))
    }
}

//! Durable, bounded parallel, opt-in account diagnostics with bounded retries and persisted progress.
use crate::{Service, host, invalid, now_ms};
use gateway_plugin_sdk::{PluginFault, call::host::*, client::HostClient};
use serde::{Deserialize, Serialize};
use serde_json::json;
mod detection;
mod timing;
pub(crate) use detection::Detection;
use timing::Timing;

// Each concurrently running full detection needs its own durable run slot.
pub(crate) const MAX_CONCURRENT_ACCOUNTS: usize = crate::domain::SLOTS;
const DEFAULT_CONCURRENCY: usize = 8;

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Schedule {
    pub enabled: bool,
    pub model: String,
    pub interval_minutes: u64,
    #[serde(default)]
    pub timing: Timing,
    pub accounts: Vec<Entry>,
    #[serde(default)]
    pub detection: Detection,
    #[serde(default)]
    pub active_account: Option<String>,
    #[serde(default = "serial")]
    pub concurrency: usize,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub account_id: String,
    pub name: String,
    pub next_at: u64,
    pub status: String,
    pub checked_at: Option<u64>,
    pub message: String,
    pub pending: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub failures: u8,
}

impl Entry {
    fn wait_for_capacity(&mut self) {
        self.status = "waiting".into();
        self.next_at = now_ms() + 30_000;
        self.message = "暂无空闲检测名额，稍后继续".into();
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Configure {
    enabled: bool,
    model: String,
    interval_minutes: u64,
    #[serde(default)]
    timing: Timing,
    #[serde(default)]
    detection: Detection,
    #[serde(default = "serial")]
    concurrency: usize,
    account_ids: Vec<String>,
    #[serde(default)]
    resume_accounts: Vec<String>,
}

fn serial() -> usize {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preview {
    interval_minutes: u64,
    timing: Timing,
}
pub(crate) fn preview(input: Preview) -> Result<serde_json::Value, PluginFault> {
    let prepared = input.timing.prepare(input.interval_minutes)?;
    let mut at = now_ms();
    let mut next = Vec::new();
    for _ in 0..3 {
        at = prepared.next_after(at)?;
        next.push(at);
    }
    Ok(json!({"next_at":next,"timezone":input.timing.timezone}))
}

pub(crate) fn migrate(input: StateMigrationRequest) -> Result<StateMigrationResult, PluginFault> {
    if input.namespace == "runs" && input.from_schema_version == 1 && input.to_schema_version == 2 {
        return Ok(StateMigrationResult {
            changes: input
                .records
                .into_iter()
                .map(|record| StateMigrationChange::Keep { key: record.key })
                .collect(),
        });
    }
    if input.namespace != "schedule"
        || !(1..=4).contains(&input.from_schema_version)
        || input.to_schema_version != 5
    {
        return Err(invalid("不支持此计划状态迁移"));
    }
    let mut changes = Vec::new();
    for record in input.records {
        if record.key != "settings" {
            return Err(invalid("计划状态键无效"));
        }
        // v5 only widens the upper bound. Keep v4 settings and pending work verbatim.
        if input.from_schema_version == 4 {
            changes.push(StateMigrationChange::Keep { key: record.key });
            continue;
        }
        let mut value = record.value;
        if !value.is_object() {
            return Err(invalid("旧计划状态无效"));
        }
        // Preserve every account's pending marker, status, due time and diagnostic history.
        if input.from_schema_version == 1 {
            value["timing"] =
                serde_json::to_value(Timing::default()).map_err(|_| invalid("计划编码失败"))?;
        }
        if input.from_schema_version < 3 {
            value["detection"] =
                serde_json::to_value(Detection::default()).map_err(|_| invalid("计划编码失败"))?;
        }
        // The per-account running marker replaces the single active account.
        if let Some(id) = value["active_account"].as_str().map(str::to_owned) {
            for entry in value["accounts"]
                .as_array_mut()
                .ok_or_else(|| invalid("旧账号状态无效"))?
            {
                if entry["account_id"] == id {
                    entry["status"] = json!("running");
                }
            }
        }
        value["active_account"] = serde_json::Value::Null;
        value["concurrency"] = json!(1);
        let _: Schedule =
            serde_json::from_value(value.clone()).map_err(|_| invalid("旧计划状态无效"))?;
        changes.push(StateMigrationChange::Replace {
            key: record.key,
            value,
        });
    }
    Ok(StateMigrationResult { changes })
}
pub(crate) async fn read(host: &HostClient) -> Result<(Schedule, Option<u64>), PluginFault> {
    let result: StateGetResult = host::metadata(
        host,
        "host.state.get",
        StateGetRequest {
            namespace: "schedule".into(),
            key: "settings".into(),
        },
    )
    .await?;
    match result.record {
        Some(record) => Ok((
            serde_json::from_value(record.value).map_err(|_| invalid("定时计划状态损坏"))?,
            Some(record.version),
        )),
        None => Ok((
            Schedule {
                interval_minutes: 360,
                concurrency: DEFAULT_CONCURRENCY,
                detection: Detection::new_detection(),
                ..Schedule::default()
            },
            None,
        )),
    }
}
async fn write(
    host: &HostClient,
    plan: &Schedule,
    version: Option<u64>,
) -> Result<(), PluginFault> {
    let _: StatePutResult = host::metadata(
        host,
        "host.state.put",
        StatePutRequest {
            namespace: "schedule".into(),
            key: "settings".into(),
            value: serde_json::to_value(plan).map_err(|_| invalid("计划编码失败"))?,
            expected_version: version,
        },
    )
    .await?;
    Ok(())
}
pub(crate) async fn save(
    service: &Service,
    host: &HostClient,
    input: Configure,
) -> Result<Schedule, PluginFault> {
    if !(1..=MAX_CONCURRENT_ACCOUNTS).contains(&input.concurrency) {
        return Err(invalid(format!(
            "并行账号数必须为 1–{MAX_CONCURRENT_ACCOUNTS}"
        )));
    }
    if !(60..=10080).contains(&input.interval_minutes)
        || input.account_ids.len() > 50
        || (input.enabled && (input.account_ids.is_empty() || input.model.trim().is_empty()))
        || input.model.len() > 128
        || input.model.chars().any(char::is_control)
    {
        return Err(invalid(
            "间隔需为 60–10080 分钟，最多选择 50 个账号，启用时必须填写模型",
        ));
    }
    let next_at = input
        .timing
        .prepare(input.interval_minutes)?
        .next_after(now_ms())?;
    input
        .detection
        .validate(service, host, &input.model, input.enabled)
        .await?;
    let available = if input.enabled {
        host::accounts(host).await?
    } else {
        vec![]
    };
    let _lock = service.state.lock().await;
    let (old, version) = read(host).await?;
    if old
        .accounts
        .iter()
        .any(|e| e.status == "running" || e.pending.is_some())
        && input.enabled
        && (old.detection != input.detection || old.model != input.model.trim())
    {
        return Err(invalid(
            "已有定时检测正在进行，请先关闭计划再修改模型或检测方法",
        ));
    }
    if old
        .accounts
        .iter()
        .any(|e| e.status == "running" && !input.account_ids.contains(&e.account_id))
    {
        return Err(invalid("请先关闭计划并保存，再移除正在检测的账号"));
    }
    if !input.enabled {
        detection::pause_active(service, host, &old).await?;
    }
    if old
        .accounts
        .iter()
        .any(|entry| entry.pending.is_some() && !input.account_ids.contains(&entry.account_id))
    {
        return Err(invalid("执行中的账号请先关闭计划，等待结果后再移除"));
    }
    let mut ids = std::collections::BTreeSet::new();
    let mut accounts = Vec::new();
    for id in input.account_ids {
        if !ids.insert(id.clone()) {
            return Err(invalid("账号不能重复"));
        }
        let account = available.iter().find(|a| a.account_id == id);
        if input.enabled && account.is_none() {
            return Err(invalid("所选账号已停用或不存在"));
        }
        let mut entry = old
            .accounts
            .iter()
            .find(|e| e.account_id == id)
            .cloned()
            .unwrap_or(Entry {
                account_id: id.clone(),
                name: account.map_or_else(|| id.clone(), |account| account.name.clone()),
                next_at,
                status: "waiting".into(),
                checked_at: None,
                message: String::new(),
                pending: None,
                run_id: None,
                failures: 0,
            });
        if input.resume_accounts.contains(&id)
            || !old.enabled
            || old.interval_minutes != input.interval_minutes
            || old.timing != input.timing
            || old.detection != input.detection
            || old.model != input.model.trim()
        {
            entry.next_at = next_at;
            // Only explicit resume clears a failed account.
            if entry.status == "paused"
                && entry.pending.is_none()
                && input.resume_accounts.contains(&id)
            {
                entry.status = "waiting".into();
                entry.message.clear();
                entry.failures = 0;
            }
        }
        if !input.enabled && entry.status == "running" {
            entry.status = "paused".into();
            entry.pending = None;
            entry.message = "计划已关闭，本轮进度已保留；勾选恢复后继续".into();
        }
        accounts.push(entry);
    }
    let plan = Schedule {
        enabled: input.enabled,
        model: input.model.trim().into(),
        interval_minutes: input.interval_minutes,
        timing: input.timing,
        accounts,
        detection: input.detection,
        active_account: None,
        concurrency: input.concurrency,
    };
    write(host, &plan, version).await?;
    Ok(plan)
}
pub(crate) async fn tick(service: &Service, host: &HostClient) -> Result<(), PluginFault> {
    let Ok(_execution) = service.execution.try_acquire() else {
        return Ok(());
    };
    // Older hosts remain serial instead of consuming retry budgets on local capacity errors.
    let maximum = host::diagnostic_concurrency(host).await;
    let (targets, full) = {
        let _lock = service.state.lock().await;
        let (mut plan, version) = read(host).await?;
        if !plan.detection.is_full() && plan.accounts.iter().any(|e| e.pending.is_some()) {
            for entry in &mut plan.accounts {
                if entry.pending.take().is_some() {
                    entry.status = "paused".into();
                    entry.message = "上次调用结果未知，已暂停；核对后手动恢复".into();
                }
            }
            write(host, &plan, version).await?;
            return Ok(());
        }
        (
            select_targets(&plan, now_ms(), maximum),
            plan.detection.is_full(),
        )
    };
    // Do not short-circuit on one error or leave detached work after cancellation.
    let results = futures_util::future::join_all(targets.iter().map(|id| async move {
        if full {
            detection::tick_reserved(service, host, id).await
        } else {
            tick_short(service, host, id).await
        }
    }))
    .await;
    results.into_iter().collect()
}
fn select_targets(plan: &Schedule, now: u64, maximum: usize) -> Vec<String> {
    if !plan.enabled {
        return vec![];
    }
    let mut entries: Vec<_> = plan
        .accounts
        .iter()
        .filter(|e| e.status == "running" || (e.status != "paused" && e.next_at <= now))
        .collect();
    entries.sort_by_key(|e| (e.status != "running", e.next_at));
    entries
        .into_iter()
        .take(
            plan.concurrency
                .min(maximum)
                .clamp(1, MAX_CONCURRENT_ACCOUNTS),
        )
        .map(|e| e.account_id.clone())
        .collect()
}
async fn tick_short(
    service: &Service,
    host: &HostClient,
    account_id: &str,
) -> Result<(), PluginFault> {
    let (id, operation, model) = {
        let _lock = service.state.lock().await;
        let (mut plan, version) = read(host).await?;
        if !plan.enabled || plan.detection.is_full() {
            return Ok(());
        }
        let now = now_ms();
        if !plan
            .accounts
            .iter()
            .any(|entry| entry.status != "paused" && entry.next_at <= now)
        {
            return Ok(());
        }
        // Calculate from the current instant, never replay a backlog of missed occurrences.
        let next_at = plan
            .timing
            .prepare(plan.interval_minutes)?
            .next_after(now)?;
        let Some(entry) = plan.accounts.iter_mut().find(|e| {
            e.account_id == account_id
                && e.status != "paused"
                && e.pending.is_none()
                && e.next_at <= now
        }) else {
            return Ok(());
        };
        let operation = crate::now_nanos().to_string();
        entry.pending = Some(operation.clone());
        entry.status = "running".into();
        entry.checked_at = Some(now_ms());
        entry.next_at = next_at;
        let id = entry.account_id.clone();
        write(host, &plan, version).await?;
        (id, operation, plan.model)
    };
    let result = async {
        // Diagnostics may target scheduling-disabled accounts; never switch identities.
        let account = host::runtime_account(host, &id).await?;
        if account.provider_id != "openai" {
            return Err(invalid("账号已删除或平台发生变化"));
        }
        host.call(
            "host.account.probe",
            json!({"account_id":id,"model":model}),
            serde_json::to_vec(
                &json!({"model":model,"input":"Reply with OK only.","max_output_tokens":32}),
            )
            .map_err(|_| invalid("探测编码失败"))?,
        )
        .await
        .map_err(|e| e.into_plugin_fault())
    }
    .await;
    let _lock = service.state.lock().await;
    let (mut plan, version) = read(host).await?;
    let Some(entry) = plan
        .accounts
        .iter_mut()
        .find(|e| e.account_id == id && e.pending.as_deref() == Some(&operation))
    else {
        return Ok(());
    };
    entry.pending = None;
    match result {
        Ok(reply)
            if reply.result["complete"] == true
                && reply.result["text"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty()) =>
        {
            entry.status = "ok".into();
            entry.failures = 0;
            entry.message = "短请求成功；未发现明确错误，额度窗口以平台返回为准".into();
        }
        Ok(_) => {
            entry.failures = entry.failures.saturating_add(1);
            entry.status = if entry.failures < 3 {
                "waiting"
            } else {
                "paused"
            }
            .into();
            if entry.failures < 3 {
                entry.next_at = now_ms() + 30_000;
            }
            entry.message = "收到空回答或截断结果，已暂停；不能据此判断风控".into();
        }
        Err(error) if host::capacity_unavailable(&error) => {
            entry.wait_for_capacity();
            return write(host, &plan, version).await;
        }
        Err(error) => {
            entry.failures = entry.failures.saturating_add(1);
            entry.status = if entry.failures < 3 {
                "waiting"
            } else {
                "paused"
            }
            .into();
            if entry.failures < 3 {
                entry.next_at = now_ms() + 30_000;
            }
            entry.message = classify(&error).into();
        }
    }
    if entry.failures > 0 && entry.failures < 3 {
        entry.message = format!("短探测失败 {}/3，下轮重试", entry.failures);
    }
    write(host, &plan, version).await
}
fn classify(error: &PluginFault) -> &'static str {
    let code = error.details.as_ref().and_then(|d| d["code"].as_str());
    if matches!(
        code,
        Some("account_deactivated" | "account_suspended" | "account_banned")
    ) {
        return "上游明确提示账号已停用或封禁，已暂停";
    }
    match error.http_status {
        Some(401) => "鉴权失败，可能需要重新授权，已暂停",
        Some(403) => "访问被拒绝，可能涉及权限、区域或风控，需人工核对；已暂停",
        Some(429) => "上游限流或额度不足，已暂停；不能据此判断封禁",
        Some(500..=599) => "上游服务异常，已暂停；不能据此判断风控",
        _ => "检测失败或超时，已暂停；不能据此判断风控",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_migration_preserves_in_progress_run_and_legacy_serial_limit() {
        let legacy = json!({"enabled":true,"model":"model","interval_minutes":360,"timing":{"mode":"daily","cron":"0 9 * * *","daily_time":"09:00","timezone":"Asia/Shanghai"},"detection":{"method":"modeltrace","tier":"fixed","claimed_model":"unified"},"active_account":"a","accounts":[{"account_id":"a","name":"name","next_at":123,"status":"running","checked_at":99,"message":"1/3","pending":null,"run_id":"0-123","failures":1}]});
        let request=serde_json::from_value(json!({"namespace":"schedule","from_schema_version":3,"to_schema_version":5,"records":[{"key":"settings","version":8,"value":legacy}]})).unwrap();
        let result = serde_json::to_value(migrate(request).unwrap()).unwrap();
        let migrated = &result["changes"][0]["value"];
        assert_eq!(migrated["accounts"], legacy["accounts"]);
        assert_eq!(migrated["detection"], legacy["detection"]);
        assert_eq!(migrated["timing"], legacy["timing"]);
        assert_eq!(migrated["concurrency"], 1);
        assert!(migrated["active_account"].is_null());
    }

    #[test]
    fn v4_plan_is_kept_verbatim_and_manifest_matches_the_runtime_limit() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../plugin.json")).unwrap();
        let schedule = manifest["state"]
            .as_array()
            .unwrap()
            .iter()
            .find(|ns| ns["namespace"] == "schedule")
            .unwrap();
        assert_eq!(schedule["schemaVersion"], 5);
        assert_eq!(schedule["migratesFrom"], json!([1, 2, 3, 4]));
        assert_eq!(
            schedule["schema"]["properties"]["concurrency"]["maximum"],
            MAX_CONCURRENT_ACCOUNTS
        );
        let request = serde_json::from_value(json!({
            "namespace":"schedule","from_schema_version":4,"to_schema_version":5,
            "records":[{"key":"settings","version":8,"value":{
                "concurrency":3,"accounts":[{"account_id":"a","status":"running","run_id":"1-123","pending":"pending"}]
            }}]
        })).unwrap();
        let result = serde_json::to_value(migrate(request).unwrap()).unwrap();
        assert_eq!(
            result["changes"],
            json!([{"key":"settings","action":"keep"}])
        );
    }

    #[test]
    fn batch_limit_prioritizes_existing_runs_and_never_admits_paused_or_future_accounts() {
        let mut plan:Schedule=serde_json::from_value(json!({"enabled":true,"model":"m","interval_minutes":60,"concurrency":3,"accounts":(0..6).map(|i|json!({"account_id":i.to_string(),"name":"n","next_at":if i==5 {999} else {0},"status":if i==0 {"paused"} else if i==4 {"running"} else {"waiting"},"checked_at":null,"message":"","pending":null})).collect::<Vec<_>>() })).unwrap();
        assert_eq!(select_targets(&plan, 100, 16), vec!["4", "1", "2"]);
        assert_eq!(select_targets(&plan, 100, 2), vec!["4", "1"]);
        plan.concurrency = 1;
        assert_eq!(select_targets(&plan, 100, 16), vec!["4"]);
        plan.enabled = false;
        assert!(select_targets(&plan, 100, 16).is_empty());
    }

    #[test]
    fn calendar_migration_keeps_timing_and_does_not_enable_full_detection() {
        let legacy = json!({"enabled":true,"model":"gpt-6-astra","interval_minutes":360,"timing":{"mode":"cron","cron":"0 9 * * *","daily_time":"09:00","timezone":"Asia/Shanghai"},"accounts":[{"account_id":"a","name":"a","next_at":123,"status":"paused","checked_at":null,"message":"old","pending":"uncertain"}]});
        let request = serde_json::from_value(json!({"namespace":"schedule","from_schema_version":2,"to_schema_version":5,"records":[{"key":"settings","version":7,"value":legacy}]})).unwrap();
        let result = serde_json::to_value(migrate(request).unwrap()).unwrap();
        let value = &result["changes"][0]["value"];
        assert_eq!(value["timing"], legacy["timing"]);
        assert_eq!(value["accounts"], legacy["accounts"]);
        assert_eq!(value["detection"]["method"], "short");
        assert!(value["active_account"].is_null());
    }

    #[test]
    fn run_migration_keeps_frozen_historical_records() {
        let request = serde_json::from_value(json!({"namespace":"runs","from_schema_version":1,"to_schema_version":2,"records":[{"key":"0","version":7,"value":{"id":"0-1","plan":{"frozen":true}}}]})).unwrap();
        let result = serde_json::to_value(migrate(request).unwrap()).unwrap();
        assert_eq!(result["changes"], json!([{"key":"0","action":"keep"}]));
    }
}

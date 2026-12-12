use crate::{
    domain::{Run, TOTAL_SLOTS, slot_from_id},
    host, invalid,
};
use gateway_plugin_sdk::{PluginFault, client::HostClient};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{cmp::Reverse, collections::VecDeque};

const INDEX_NAMESPACE: &str = "history-index";
const INDEX_KEY: &str = "index";
const ARCHIVE_NAMESPACES: [&str; 4] = ["history-0", "history-1", "history-2", "history-3"];
const ARCHIVE_CAPACITY: usize = 128;
const PAGE_SIZE: usize = 16;

// One spare slot keeps the previous index readable until the new report and index are durable.
const ARCHIVE_SLOTS: usize = ARCHIVE_CAPACITY + 1;

#[derive(Default, Deserialize, Serialize)]
struct Index {
    entries: VecDeque<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<Entry>,
}

impl Index {
    fn entries(&self) -> impl DoubleEndedIterator<Item = &Entry> {
        self.entries.iter().chain(self.pending.iter())
    }
}

#[derive(Deserialize, Serialize)]
struct Entry {
    id: String,
    updated_at: u64,
    slot: usize,
}

async fn read_index(host: &HostClient) -> Result<(Index, Option<u64>), PluginFault> {
    match host::state_get(host, INDEX_NAMESPACE, INDEX_KEY.into()).await? {
        Some(record) => {
            let index: Index = serde_json::from_value(record.value)
                .map_err(|_| invalid("检测历史索引格式错误"))?;
            Ok((index, Some(record.version)))
        }
        None => Ok((Index::default(), None)),
    }
}

fn archive_key(slot: usize) -> (&'static str, String) {
    (
        ARCHIVE_NAMESPACES[slot % ARCHIVE_NAMESPACES.len()],
        format!("archived-{slot}"),
    )
}

async fn read_entry(host: &HostClient, entry: &Entry) -> Result<Run, PluginFault> {
    let (namespace, key) = archive_key(entry.slot);
    host::read_run(host, namespace, key)
        .await?
        .map(|(run, _)| run)
        .filter(|run| run.id == entry.id)
        .ok_or_else(|| invalid("检测历史索引与报告不一致"))
}

pub async fn archived(host: &HostClient, id: &str) -> Result<Option<Run>, PluginFault> {
    let (index, _) = read_index(host).await?;
    match index.entries().find(|entry| entry.id == id) {
        Some(entry) => Ok(Some(read_entry(host, entry).await?)),
        None => Ok(None),
    }
}

// The pending entry becomes visible only after the live slot is replaced. Once visible,
// publish it before reusing any archive slot that the index still references.
pub async fn preserve(host: &HostClient, run: &Run) -> Result<(), PluginFault> {
    let (mut index, mut version) = read_index(host).await?;
    // The preceding replacement may have been in the other pool. Check its
    // exact live ID before publishing the backup as a separate history entry.
    if let Some(entry) = index.pending.take()
        && host::read(host, slot_from_id(&entry.id)?)
            .await?
            .is_none_or(|(current, _)| current.id != entry.id)
    {
        index.entries.push_back(entry);
        if index.entries.len() > ARCHIVE_CAPACITY {
            index.entries.pop_front();
        }
        version =
            Some(host::state_put(host, INDEX_NAMESPACE, INDEX_KEY.into(), &index, version).await?);
    }
    let slot = index
        .entries
        .back()
        .map_or(0, |entry| (entry.slot + 1) % ARCHIVE_SLOTS);
    let (namespace, key) = archive_key(slot);
    let previous = host::state_get(host, namespace, key.clone()).await?;
    host::state_put(host, namespace, key, run, previous.map(|r| r.version)).await?;

    index.pending = Some(Entry {
        id: run.id.clone(),
        updated_at: run.updated_at,
        slot,
    });
    host::state_put(host, INDEX_NAMESPACE, INDEX_KEY.into(), &index, version).await?;
    Ok(())
}

pub async fn live_runs(
    host: &HostClient,
    slots: std::ops::Range<usize>,
) -> Result<Vec<(Run, u64)>, PluginFault> {
    let mut runs = Vec::new();
    for slot in slots {
        if let Some(run) = host::read(host, slot).await? {
            runs.push(run);
        }
    }
    Ok(runs)
}

enum Record<'a> {
    Live(&'a Run),
    Archived(&'a Entry),
}

impl<'a> Record<'a> {
    fn order(&self) -> (u64, u128, &'a str) {
        let (updated_at, id) = match self {
            Self::Live(run) => (run.updated_at, run.id.as_str()),
            Self::Archived(entry) => (entry.updated_at, entry.id.as_str()),
        };
        let sequence = id
            .split_once('-')
            .and_then(|(_, suffix)| suffix.parse().ok())
            .unwrap_or_default();
        (updated_at, sequence, id)
    }
}

pub async fn page(host: &HostClient, query: &str) -> Result<Value, PluginFault> {
    let requested_page = if query.is_empty() {
        1
    } else {
        query
            .strip_prefix("page=")
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|page| *page > 0)
            .ok_or_else(|| invalid("检测历史页码无效"))?
    };
    let live = live_runs(host, 0..TOTAL_SLOTS).await?;
    let (index, _) = read_index(host).await?;
    let mut records: Vec<_> = live
        .iter()
        .map(|(run, _)| Record::Live(run))
        .chain(
            index
                .entries()
                .rev()
                // A cancelled replacement can leave the same run in both stores.
                .filter(|entry| !live.iter().any(|(run, _)| run.id == entry.id))
                .take(ARCHIVE_CAPACITY)
                .map(Record::Archived),
        )
        .collect();
    records.sort_unstable_by_key(|record| Reverse(record.order()));
    let total = records.len();
    let page = requested_page.min(total.div_ceil(PAGE_SIZE).max(1));
    let mut runs = Vec::new();
    for record in records
        .into_iter()
        .skip((page - 1) * PAGE_SIZE)
        .take(PAGE_SIZE)
    {
        let summary = match record {
            Record::Live(run) => run.summary(),
            Record::Archived(entry) => read_entry(host, entry).await?.summary(),
        };
        runs.push(summary);
    }
    Ok(json!({"runs":runs,"total":total,"page":page,"page_size":PAGE_SIZE}))
}

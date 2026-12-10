//! DeepSeek Harness usage counted once, on the Mac where each model call happens.
//!
//! The user's icloud-sync plugin records, as each call is billed, this Mac's own calls per
//! UTC+8 day (it skips another Mac's synced events, inherited seed history and repeats).
//! Those totals are disjoint between Macs, so the shared result is a plain sum: no session
//! logs are re-read and no call records are exchanged. HomeCraft only reads the plugin's
//! small file, shares it as one small iCloud file per Mac, and adds them up.
//!
//! History before every Mac recorded is not in those files. The switch therefore waits
//! until all Macs with Harness usage record, compares complete days against the established
//! call records, and only on agreement freezes the earlier days as daily totals and stops
//! the call-record machinery. Until then nothing changes for the shown numbers.
use super::{Day, DeviceUsage, LIMIT, Ledger, NAME, Origin, PROVIDER, day_id, reading};
use crate::usage::{self, Reading};
use anyhow::Result;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

/// Shared summary files, one per Mac, beside the other AI usage files.
pub const SHARED_DIR: &str = "Harness-meter";
const STATE_FILE: &str = ".harness-meter.json";
const MAX_FILE: u64 = 1024 * 1024;
const MAX_DEVICES: usize = 8;
/// Relative difference accepted between the two countings of one day. The call records
/// count a conflict copy's shared prefix again; the plugin counts each message once.
const TOLERANCE: f64 = 0.02;

/// One DSH data folder's own billed calls: [input, output, cached, calls] per yyyymmdd.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    pub device: String,
    /// Milliseconds: when this folder started recording.
    pub since: i64,
    pub days: BTreeMap<i64, [u64; 4]>,
}
impl Device {
    pub fn valid(&self) -> bool {
        self.device.len() == 16
            && self
                .device
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && (1_735_689_600_000..=4_102_444_800_000).contains(&self.since)
            && self.days.len() <= 400
            && self.days.iter().all(|(d, v)| {
                date(*d).is_some()
                    && v[2] <= v[0]
                    && v[0].checked_add(v[1]).is_some_and(|n| n <= LIMIT / 8)
                    && v[3] <= LIMIT / 8
            })
    }
}
/// What one Mac shares: its devices and when HomeCraft there last confirmed them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub version: u8,
    pub origin: Origin,
    /// Unix seconds. A new day is confirmed once, so peers know earlier days are complete.
    pub at: i64,
    pub devices: Vec<Device>,
}
impl Source {
    pub fn valid(&self) -> bool {
        self.version == 1
            && self.origin.valid()
            && (1_735_689_600..=4_102_444_800).contains(&self.at)
            && self.devices.len() <= MAX_DEVICES
            && self.devices.iter().all(Device::valid)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub records: [u64; 4],
    pub meter: [u64; 4],
    pub ok: bool,
}
/// The switch, kept privately on this Mac. `day == 0`: still on call records.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    pub version: u8,
    /// First day counted from the plugin (yyyymmdd); earlier days come from `frozen`.
    pub day: i64,
    pub frozen: BTreeMap<i64, [u64; 4]>,
    /// Complete days compared before the switch, each once.
    pub checked: BTreeMap<i64, Check>,
}
impl Switch {
    pub fn active(&self) -> bool {
        self.day > 0
    }
}

fn date(id: i64) -> Option<NaiveDate> {
    super::ledger::date(id)
}
fn add(into: &mut [u64; 4], v: &[u64; 4]) {
    for (a, b) in into.iter_mut().zip(v) {
        *a = a.saturating_add(*b);
    }
}
fn to_day(v: [u64; 4]) -> Day {
    Day {
        input: v[0],
        output: v[1],
        cached: v[2],
        calls: v[3],
    }
}

/// The plugin's folder of per-device files; `HOMECRAFT_HARNESS_METER` overrides it.
pub fn local_dir() -> Option<PathBuf> {
    std::env::var_os("HOMECRAFT_HARNESS_METER")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join("Library/Application Support/dsh-icloud-sync/meter"))
        })
}
/// Only the fields HomeCraft uses; the plugin keeps more (open attempts, recent ids).
#[derive(Deserialize)]
struct PluginFile {
    format: u8,
    device: String,
    since: i64,
    days: BTreeMap<String, [u64; 4]>,
}
/// This Mac's devices. A file is parsed again only when it changed.
pub fn read_local(dir: &Path) -> Vec<Device> {
    type Parsed = HashMap<PathBuf, (crate::cloud::Stamp, Option<Device>)>;
    static CACHE: OnceLock<Mutex<Parsed>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut out = vec![];
    let mut seen = vec![];
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !(name.len() == 21 && name.ends_with(".json")) {
            continue;
        }
        let Some(stamp) = crate::cloud::stamp(&path) else {
            continue;
        };
        seen.push(path.clone());
        let device = match cache.get(&path) {
            Some((old, device)) if *old == stamp => device.clone(),
            _ => {
                let device = crate::config::read_private_bounded::<PluginFile>(&path, MAX_FILE)
                    .ok()
                    .filter(|f| f.format == 1 && f.device == name[..16])
                    .and_then(|f| {
                        let days = f
                            .days
                            .into_iter()
                            .map(|(d, v)| d.parse().ok().map(|d| (d, v)))
                            .collect::<Option<_>>()?;
                        Some(Device {
                            device: f.device,
                            since: f.since,
                            days,
                        })
                    })
                    .filter(Device::valid);
                cache.insert(path.clone(), (stamp, device.clone()));
                device
            }
        };
        out.extend(device);
    }
    cache.retain(|p, _| seen.contains(p));
    out.sort_by(|a, b| a.device.cmp(&b.device));
    out.truncate(MAX_DEVICES);
    out
}

pub fn load(root: &Path) -> Switch {
    crate::config::read_private_bounded::<Switch>(&root.join(STATE_FILE), MAX_FILE)
        .ok()
        .filter(|s| s.version == 1)
        .unwrap_or_default()
}
pub fn save(root: &Path, switch: &Switch) -> Result<()> {
    crate::cloud::atomic(&root.join(STATE_FILE), &serde_json::to_vec(switch)?)?;
    Ok(())
}
/// Whether this Mac counts from the plugin: also read by the log reader, which then stops.
pub fn active(root: &Path) -> bool {
    load(root).active()
}

fn close(records: &[u64; 4], meter: &[u64; 4]) -> bool {
    let near = |a: u64, b: u64| {
        let (a, b) = (a as f64, b as f64);
        (a - b).abs() <= TOLERANCE * a.max(b)
    };
    near(records[0] + records[1], meter[0] + meter[1]) && near(records[3], meter[3])
}

/// Compare complete days and switch once both countings agree. `ledgers` are the merged
/// call records of every Mac (`origin id`, records); `sources` every Mac's meter totals.
/// Returns whether `switch` changed (to be saved). Each day is compared once.
pub fn evaluate(
    today: NaiveDate,
    ledgers: &[(String, Ledger)],
    sources: &BTreeMap<String, Source>,
    switch: &mut Switch,
) -> bool {
    if switch.active() || ledgers.is_empty() {
        return false;
    }
    let recent = day_id(today - chrono::Duration::days(40));
    // Every Mac with recent call records must record, and must have confirmed its totals
    // after the day being compared.
    let mut start = 0;
    let mut complete = i64::MAX;
    for (origin, ledger) in ledgers.iter().filter(|(_, l)| l.day >= recent) {
        let Some(source) = sources.get(origin).filter(|s| !s.devices.is_empty()) else {
            return false;
        };
        start = start.max(
            source
                .devices
                .iter()
                .map(|d| d.since)
                .max()
                .unwrap_or(i64::MAX),
        );
        let confirmed = chrono::DateTime::from_timestamp(source.at, 0)
            .map(|t| day_id((t + chrono::Duration::hours(8)).date_naive()))
            .unwrap_or(0);
        complete = complete.min(ledger.day).min(confirmed);
    }
    let Some(first) = chrono::DateTime::from_timestamp_millis(start)
        .map(|t| (t + chrono::Duration::hours(8)).date_naive() + chrono::Duration::days(1))
    else {
        return false;
    };
    let first = day_id(first);
    // Days fully recorded everywhere, not compared yet. The union below keeps only calls of
    // the current week and month: an older day would compare against nothing and record a
    // false disagreement that holds the switch back for a week.
    let covered = day_id(super::ledger::first(today));
    let due = |d: i64| d >= first && d >= covered && d < complete && d < day_id(today);
    let mut days = (0..40)
        .map(|n| day_id(today - chrono::Duration::days(n)))
        .filter(|d| due(*d) && !switch.checked.contains_key(d))
        .collect::<Vec<_>>();
    if days.is_empty() {
        return false;
    }
    days.sort();
    let Ok(records) = Ledger::union(today, ledgers.iter().map(|(_, l)| l)).and_then(|l| l.days())
    else {
        return false;
    };
    for d in days {
        let mut by_records = [0; 4];
        if let Some(v) = date(d).and_then(|d| records.get(&d)) {
            by_records = [v.input, v.output, v.cached, v.calls];
        }
        let mut by_meter = [0; 4];
        for device in sources.values().flat_map(|s| &s.devices) {
            if let Some(v) = device.days.get(&d) {
                add(&mut by_meter, v);
            }
        }
        switch.checked.insert(
            d,
            Check {
                records: by_records,
                meter: by_meter,
                ok: close(&by_records, &by_meter),
            },
        );
    }
    // Agreement on days with usage, and no disagreement in the last week.
    let week = day_id(today - chrono::Duration::days(7));
    let checked = switch.checked.range(week..).map(|(_, c)| c);
    let agreed = checked.clone().any(|c| c.ok && c.records[3] > 0);
    if agreed && checked.clone().all(|c| c.ok) {
        switch.day = first;
        switch.frozen = records
            .iter()
            .map(|(d, v)| (day_id(*d), [v.input, v.output, v.cached, v.calls]))
            .filter(|(d, _)| *d < first)
            .collect();
    }
    switch.checked.retain(|d, _| *d >= recent);
    true
}

/// The shared result once switched: frozen earlier days plus every Mac's recorded days.
/// The packet carries no origin: it is a final total, never a new observation of this Mac.
pub fn resolve(
    today: NaiveDate,
    switch: &Switch,
    own: &Origin,
    local: &[Device],
    peers: &BTreeMap<String, Source>,
) -> Result<Reading> {
    let mut macs: Vec<(Origin, Vec<&Device>)> = vec![(own.clone(), local.iter().collect())];
    for source in peers
        .iter()
        .filter(|(id, _)| **id != own.id)
        .map(|(_, s)| s)
    {
        macs.push((source.origin.clone(), source.devices.iter().collect()));
    }
    let mut days = BTreeMap::<NaiveDate, Day>::new();
    for (d, v) in &switch.frozen {
        if *d < switch.day
            && let Some(d) = date(*d)
        {
            days.entry(d).or_default().add(to_day(*v))?;
        }
    }
    let mut per_mac = vec![];
    for (origin, devices) in &macs {
        let mut own_days = BTreeMap::<NaiveDate, Day>::new();
        for device in devices {
            for (d, v) in device.days.range(switch.day..) {
                if let Some(d) = date(*d) {
                    days.entry(d).or_default().add(to_day(*v))?;
                    own_days.entry(d).or_default().add(to_day(*v))?;
                }
            }
        }
        if !devices.is_empty() {
            per_mac.push((origin.clone(), own_days));
        }
    }
    let mut r = reading(&days, today, own.clone())?;
    r.packet.o = None;
    r.tokens.metered = true;
    r.source = "DeepSeek Harness · 插件逐次计量".into();
    r.tokens.note = format!(
        "{} 台 Mac 各计本机调用 · UTC+8；缓存已含在输入中",
        per_mac.len()
    );
    // Per-Mac rows show what each recorded since the switch.
    for (origin, own_days) in per_mac {
        if let Ok(mut view) = reading(&own_days, today, origin.clone()) {
            view.packet.t = r.packet.t;
            let device = DeviceUsage::from_reading(&view);
            r.tokens.device_periods.insert(origin.id.clone(), {
                let mut p = view.packet.clone();
                p.o = None;
                p
            });
            r.tokens.devices.extend(device);
        }
    }
    r.packet.encode()?;
    Ok(r)
}

/// The local placeholder while switched: the log reader does nothing.
pub fn placeholder() -> Reading {
    let mut r = usage::empty(PROVIDER, 0, "由插件计量汇总");
    r.packet.n = Some(NAME.into());
    r.tokens.metered = true;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(id: i64) -> NaiveDate {
        date(id).unwrap()
    }
    fn origin(id: &str) -> Origin {
        Origin {
            id: id.into(),
            name: format!("Mac-{}", &id[..1]),
        }
    }
    fn millis(d: i64, hour: u32) -> i64 {
        day(d)
            .and_hms_opt(hour, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp_millis()
            - 8 * 3_600_000
    }
    fn ledger(mac: &str, today: i64, calls: &[(i64, u64)]) -> Ledger {
        Ledger::new(
            day(today),
            calls
                .iter()
                .enumerate()
                .map(|(i, (d, n))| super::super::Call {
                    through: None,
                    usage_time: false,
                    retain_day: None,
                    key: super::super::Call::key(&format!("{mac}-{i}"), 1, 1, 0),
                    at: millis(*d, 12),
                    revision: 1,
                    settled: true,
                    tokens: [*n, 1, 0],
                }),
        )
        .unwrap()
    }
    fn source(id: &str, since: i64, at_day: i64, days: &[(i64, [u64; 4])]) -> Source {
        Source {
            version: 1,
            origin: origin(id),
            at: millis(at_day, 1) / 1000,
            devices: vec![Device {
                device: format!("{:0>16}", &id[..1]),
                since,
                days: days.iter().copied().collect(),
            }],
        }
    }

    #[test]
    fn switches_only_after_every_mac_records_and_a_complete_day_agrees() {
        let a = "1111111111111111";
        let b = "2222222222222222";
        let today = day(20261203);
        // Mac a: calls on Dec 1 and 2; Mac b: on Nov 30 and Dec 2.
        let ledgers = vec![
            (
                a.to_string(),
                ledger(a, 20261203, &[(20261201, 100), (20261202, 50)]),
            ),
            (
                b.to_string(),
                ledger(b, 20261203, &[(20261130, 7), (20261202, 30)]),
            ),
        ];
        let mut sources = BTreeMap::new();
        sources.insert(
            a.to_string(),
            source(
                a,
                millis(20261130, 9),
                20261203,
                &[(20261202, [50, 1, 0, 1])],
            ),
        );
        let mut switch = Switch {
            version: 1,
            ..Default::default()
        };
        // Mac b does not record yet: nothing is compared.
        assert!(!evaluate(today, &ledgers, &sources, &mut switch));
        sources.insert(
            b.to_string(),
            source(
                b,
                millis(20261201, 9),
                20261203,
                &[(20261202, [30, 1, 0, 1])],
            ),
        );
        // Both record from Dec 2 (the first full day after the later start): Dec 2 agrees.
        assert!(evaluate(today, &ledgers, &sources, &mut switch));
        assert_eq!(switch.day, 20261202);
        assert!(switch.checked[&20261202].ok);
        assert_eq!(switch.frozen[&20261201], [100, 1, 0, 1]);
        assert_eq!(switch.frozen[&20261130], [7, 1, 0, 1]);
        assert!(!switch.frozen.contains_key(&20261202));
        // Nothing is compared again.
        assert!(!evaluate(today, &ledgers, &sources, &mut switch));
    }

    #[test]
    fn days_before_the_records_window_are_not_compared() {
        let a = "1111111111111111";
        // Thursday Dec 3: the records cover Monday Nov 30 onward, not Sunday Nov 29.
        let today = day(20261203);
        let ledgers = vec![(a.to_string(), ledger(a, 20261203, &[(20261202, 100)]))];
        let mut sources = BTreeMap::new();
        sources.insert(
            a.to_string(),
            source(
                a,
                millis(20261127, 9),
                20261203,
                &[(20261129, [40, 1, 0, 1]), (20261202, [100, 1, 0, 1])],
            ),
        );
        let mut switch = Switch {
            version: 1,
            ..Default::default()
        };
        assert!(evaluate(today, &ledgers, &sources, &mut switch));
        assert!(!switch.checked.contains_key(&20261129));
        assert!(switch.checked[&20261202].ok);
        assert!(switch.active());
    }

    #[test]
    fn a_disagreeing_or_unconfirmed_day_keeps_the_call_records() {
        let a = "1111111111111111";
        let today = day(20261203);
        let ledgers = vec![(a.to_string(), ledger(a, 20261203, &[(20261202, 100)]))];
        let mut sources = BTreeMap::new();
        // Confirmed only on Dec 2: Dec 2 is not complete yet.
        sources.insert(
            a.to_string(),
            source(
                a,
                millis(20261201, 9),
                20261202,
                &[(20261202, [100, 1, 0, 1])],
            ),
        );
        let mut switch = Switch {
            version: 1,
            ..Default::default()
        };
        assert!(!evaluate(today, &ledgers, &sources, &mut switch));
        // Confirmed after the day, but the plugin missed most of it.
        sources.insert(
            a.to_string(),
            source(
                a,
                millis(20261201, 9),
                20261203,
                &[(20261202, [60, 1, 0, 1])],
            ),
        );
        assert!(evaluate(today, &ledgers, &sources, &mut switch));
        assert!(!switch.active());
        assert!(!switch.checked[&20261202].ok);
        // The day is not compared twice.
        assert!(!evaluate(today, &ledgers, &sources, &mut switch));
        // A later agreeing day does not override a disagreement within the week.
        let ledgers = vec![(
            a.to_string(),
            ledger(a, 20261204, &[(20261202, 100), (20261203, 10)]),
        )];
        sources.insert(
            a.to_string(),
            source(
                a,
                millis(20261201, 9),
                20261204,
                &[(20261202, [60, 1, 0, 1]), (20261203, [10, 1, 0, 1])],
            ),
        );
        assert!(evaluate(day(20261204), &ledgers, &sources, &mut switch));
        assert!(switch.checked[&20261203].ok && !switch.active());
    }

    #[test]
    fn resolved_totals_add_frozen_days_and_every_mac_once() {
        let a = origin("1111111111111111");
        let switch = Switch {
            version: 1,
            day: 20261202,
            frozen: [
                (20261130, [7, 1, 0, 1]),
                (20261201, [100, 1, 0, 1]),
                (20261202, [999, 0, 0, 9]),
            ]
            .into_iter()
            .collect(),
            checked: BTreeMap::new(),
        };
        let local = vec![Device {
            device: "000000000000000a".into(),
            since: millis(20261130, 9),
            days: [
                (20261201, [5, 0, 0, 1]),
                (20261202, [50, 1, 0, 1]),
                (20261203, [20, 2, 10, 2]),
            ]
            .into_iter()
            .collect(),
        }];
        let mut peers = BTreeMap::new();
        peers.insert(
            "2222222222222222".to_string(),
            source(
                "2222222222222222",
                millis(20261201, 9),
                20261203,
                &[(20261203, [3, 1, 0, 1])],
            ),
        );
        // A stale copy of this Mac's own shared file is not added again.
        peers.insert(
            a.id.clone(),
            source(
                &a.id,
                millis(20261130, 9),
                20261203,
                &[(20261203, [20, 2, 10, 2])],
            ),
        );
        let r = resolve(day(20261203), &switch, &a, &local, &peers).unwrap();
        assert!(r.packet.o.is_none() && r.tokens.metered);
        assert_eq!(r.packet.d, Some([20261203, 26]));
        // Week of Monday Nov 30: frozen 8 + 101, then recorded 51 + 22 + 4.
        assert_eq!(r.packet.wt, Some([20261130, 8 + 101 + 51 + 22 + 4]));
        // December: frozen Dec 1, then recorded.
        assert_eq!(r.packet.mt, Some([20261201, 101 + 51 + 22 + 4]));
        assert_eq!(r.packet.u, Some([23, 3, 10, 3, 3]));
        assert_eq!(r.tokens.devices.len(), 2);
        assert_eq!(r.tokens.device_periods.len(), 2);
        // The final total is never taken up again as a new observation of this Mac.
        assert!(super::super::DeviceUsage::from_reading(&r).is_none());
    }

    #[test]
    fn plugin_files_are_read_once_per_change_and_validated() {
        let dir =
            std::env::temp_dir().join(format!("homecraft-meter-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let write = |name: &str, text: &str| {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        };
        let since = millis(20261201, 9);
        write(
            "0123456789abcdef.json",
            &format!(
                r#"{{"format":1,"device":"0123456789abcdef","name":"x","since":{since},"updated":{since},"days":{{"20261202":[10,2,4,1]}},"open":{{}},"ids":{{}}}}"#
            ),
        );
        write(
            "fedcba9876543210.json",
            r#"{"format":1,"device":"0000000000000000","since":0,"days":{}}"#,
        );
        write("notes.json", "{}");
        let devices = read_local(&dir);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].days[&20261202], [10, 2, 4, 1]);
        write(
            "0123456789abcdef.json",
            &format!(
                r#"{{"format":1,"device":"0123456789abcdef","since":{since},"days":{{"20261202":[11,2,4,2]}}}}"#
            ),
        );
        assert_eq!(read_local(&dir)[0].days[&20261202], [11, 2, 4, 2]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

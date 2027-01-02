//! Collecte des métriques système (sysinfo), volontairement minimale.

use objc2::{rc::autoreleasepool, runtime::AnyObject};
use objc2_foundation::{
    NSArray, NSNumber, NSString, NSURL, NSURLResourceKey,
    NSURLVolumeAvailableCapacityForImportantUsageKey, NSURLVolumeAvailableCapacityKey,
    NSURLVolumeTotalCapacityKey,
};
use std::collections::HashMap;
use sysinfo::{Components, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Clone, Debug, Default)]
pub struct ProcInfo {
    pub name: String,
    /// % CPU façon Moniteur d'activité (100 % = un cœur).
    pub cpu: f32,
    pub mem: u64,
    /// Nombre de processus regroupés sous ce nom.
    pub count: u32,
    /// PID de l'instance la plus active du groupe.
    pub pid: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ProcTop {
    pub by_cpu: Vec<ProcInfo>,
    pub by_mem: Vec<ProcInfo>,
    /// Processus au nom de mineur connu (quel que soit leur CPU).
    pub extra: Vec<ProcInfo>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disk_avail: u64,
    pub disk_total: u64,
    pub temp: Option<f32>,
    /// Présent uniquement quand la liste des processus a été rafraîchie.
    pub procs: Option<ProcTop>,
}

impl Snapshot {
    pub fn mem_pct(&self) -> f32 {
        pct(self.mem_used, self.mem_total)
    }
    pub fn disk_free_pct(&self) -> f32 {
        pct(self.disk_avail, self.disk_total)
    }
}

fn pct(a: u64, b: u64) -> f32 {
    if b == 0 {
        0.0
    } else {
        a as f32 * 100.0 / b as f32
    }
}

/// Format français : « 10,2 Go », « 16 Go », « 120 Go ».
pub fn fmt_go(bytes: u64) -> String {
    let gb = bytes as f64 / 1_000_000_000.0;
    if gb >= 100.0 {
        return format!("{gb:.0} Go");
    }
    let s = format!("{gb:.1}").replace('.', ",");
    format!("{} Go", s.strip_suffix(",0").unwrap_or(&s))
}

/// Mémoire d'un processus : « 1,2 Go » ou « 340 Mo ».
pub fn fmt_mem(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        fmt_go(bytes)
    } else {
        format!("{} Mo", bytes / 1_000_000)
    }
}

fn proc_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing().with_cpu().with_memory()
}

const TEMP_KEYWORDS: [&str; 4] = ["cpu", "tdie", "soc", "core"];

/// Éléments coûteux à relever en plus du CPU global et de la mémoire.
#[derive(Clone, Copy, Default)]
pub struct Refresh {
    pub procs: bool,
    pub temp: bool,
    pub disk: bool,
}

impl Refresh {
    pub const ALL: Refresh = Refresh {
        procs: true,
        temp: true,
        disk: true,
    };
    pub const NONE: Refresh = Refresh {
        procs: false,
        temp: false,
        disk: false,
    };
}

/// (libre, total) du volume des données de macOS, sinon de la racine. Ce volume
/// seul : interroger tous les volumes montés solliciterait un disque externe en veille.
fn main_disk() -> Option<(u64, u64)> {
    volume_space("/System/Volumes/Data").or_else(|| volume_space("/"))
}

/// Espace (libre, total) d'un volume, « libre » au sens du Finder : ce que macOS
/// peut purger compte comme libre.
fn volume_space(mount: &str) -> Option<(u64, u64)> {
    autoreleasepool(|_| {
        // NSURL garde ses valeurs en mémoire : une URL neuve à chaque relevé.
        let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(mount), true);
        let (total, important, plain) = unsafe {
            (
                NSURLVolumeTotalCapacityKey,
                NSURLVolumeAvailableCapacityForImportantUsageKey,
                NSURLVolumeAvailableCapacityKey,
            )
        };
        let values = url
            .resourceValuesForKeys_error(&NSArray::from_slice(&[total, important, plain]))
            .ok()?;
        let read = |key: &NSURLResourceKey| {
            let v: objc2::rc::Retained<AnyObject> = values.objectForKey(key)?;
            let n = v.downcast::<NSNumber>().ok()?;
            Some(n.unsignedLongLongValue()).filter(|n| *n != 0)
        };
        Some((read(important).or_else(|| read(plain))?, read(total)?))
    })
}

pub struct Sampler {
    sys: System,
    components: Option<Components>,
    temp: Option<f32>,
    disk: (u64, u64),
}

impl Sampler {
    pub fn new() -> Result<Self, sysinfo::Error> {
        let mut sys = System::new()?;
        // Amorçage : le CPU (global et par processus) se calcule entre deux relevés.
        sys.refresh_cpu_usage();
        sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, proc_kind());
        Ok(Self {
            sys,
            components: Components::new_with_refreshed_list().ok(),
            temp: None,
            disk: (0, 0),
        })
    }

    /// CPU global et mémoire à chaque appel ; le reste selon `r` (les valeurs
    /// disque et température sont conservées entre deux relevés).
    pub fn sample(&mut self, r: Refresh) -> Snapshot {
        self.sys.refresh_cpu_usage();
        self.sys
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        if (r.disk || self.disk == (0, 0))
            && let Some(d) = main_disk()
        {
            self.disk = d;
        }
        let (disk_avail, disk_total) = self.disk;
        if r.temp {
            self.temp = self.read_temp();
        }
        let procs = r.procs.then(|| self.top_processes());
        let total = self.sys.total_memory();
        Snapshot {
            cpu: self.sys.global_cpu_usage(),
            mem_used: total.saturating_sub(self.sys.available_memory()),
            mem_total: total,
            disk_avail,
            disk_total,
            temp: self.temp,
            procs,
        }
    }

    fn read_temp(&mut self) -> Option<f32> {
        let comps = self.components.as_mut()?;
        comps.refresh(true);
        comps
            .iter()
            .filter(|c| {
                let l = c.label().to_lowercase();
                TEMP_KEYWORDS.iter().any(|k| l.contains(k))
            })
            .filter_map(|c| c.temperature())
            .filter(|t| t.is_finite() && *t > 0.0 && *t < 150.0)
            .fold(None, |acc: Option<f32>, t| {
                Some(acc.map_or(t, |a| a.max(t)))
            })
    }

    /// Liste brute des composants (pour `--dump`).
    pub fn raw_components(&self) -> Vec<(String, Option<f32>)> {
        self.components
            .iter()
            .flat_map(|c| c.iter())
            .map(|c| (c.label().to_string(), c.temperature()))
            .collect()
    }

    fn top_processes(&mut self) -> ProcTop {
        self.sys
            .refresh_processes_specifics(ProcessesToUpdate::All, true, proc_kind());
        let mut map: HashMap<String, (ProcInfo, f32)> = HashMap::new();
        for (pid, p) in self.sys.processes() {
            // Regroupe « Foo Helper (Renderer) » et « Foo Helper (GPU) » sous « Foo Helper ».
            let name = crate::known::strip_decor(&p.name().to_string_lossy()).to_string();
            let (e, best) = map.entry(name.clone()).or_insert((
                ProcInfo {
                    name,
                    pid: pid.as_u32(),
                    ..Default::default()
                },
                -1.0,
            ));
            e.cpu += p.cpu_usage();
            e.mem += p.memory();
            e.count += 1;
            if p.cpu_usage() > *best {
                *best = p.cpu_usage();
                e.pid = pid.as_u32();
            }
        }
        let all: Vec<ProcInfo> = map.into_values().map(|(p, _)| p).collect();
        let mut extra: Vec<ProcInfo> = all
            .iter()
            .filter(|p| crate::security::miner_name(&p.name).is_some())
            .take(5)
            .cloned()
            .collect();
        extra.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        let mut by_cpu = all.clone();
        by_cpu.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        by_cpu.truncate(5);
        let mut by_mem = all;
        by_mem.sort_by_key(|p| std::cmp::Reverse(p.mem));
        by_mem.truncate(5);
        ProcTop {
            by_cpu,
            by_mem,
            extra,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Même espace que sysinfo, qui relit tous les volumes.
    #[test]
    fn main_disk_matches_sysinfo() {
        let (avail, total) = main_disk().expect("volume principal");
        let disks = sysinfo::Disks::new_with_refreshed_list().expect("liste des volumes");
        let same = ["/System/Volumes/Data", "/"]
            .iter()
            .find_map(|m| {
                disks
                    .iter()
                    .find(|d| d.mount_point() == std::path::Path::new(m))
            })
            .expect("même volume");
        assert_eq!(total, same.total_space());
        // D'autres programmes écrivent pendant le test.
        assert!(avail.abs_diff(same.available_space()) < 1_000_000_000);
    }

    #[test]
    fn unknown_volume_has_no_space() {
        assert_eq!(volume_space("/Volumes/absent-de-ce-mac"), None);
    }

    #[test]
    fn formats_in_french() {
        assert_eq!(fmt_go(16_000_000_000), "16 Go");
        assert_eq!(fmt_go(10_200_000_000), "10,2 Go");
        assert_eq!(fmt_go(120_400_000_000), "120 Go");
        assert_eq!(fmt_mem(340_000_000), "340 Mo");
        assert_eq!(fmt_mem(1_200_000_000), "1,2 Go");
    }
}

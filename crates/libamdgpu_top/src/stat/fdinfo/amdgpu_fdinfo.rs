use std::fs;
use std::io::Read;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use super::ProcInfo;
use crate::stat;

// ref: drivers/gpu/drm/amd/amdgpu/amdgpu_fdinfo.c

static PID: LazyLock<i32> = LazyLock::new(|| {
    std::process::id() as i32
});

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, PartialOrd)]
pub struct FdInfoUsage {
    // client_id: usize,
    pub cpu: i64, // %
    pub vram_usage: u64, // KiB
    pub gtt_usage: u64, // KiB
    pub system_cpu_memory_usage: u64, // KiB, from Linux Kernel v6.4
    pub amd_evicted_vram: u64, // KiB, from Linux Kernel v6.4
    pub amd_requested_vram: u64, // KiB, from Linux Kernel v6.4
    pub amd_requested_gtt: u64, // KiB, from Linux Kernel v6.4
    pub drm_total_vram: u64,
    pub drm_total_gtt: u64,
    pub drm_total_cpu: u64,
    pub drm_shared_vram: u64,
    pub drm_shared_gtt: u64,
    pub drm_shared_cpu: u64,
    pub drm_resident_vram: u64,
    pub drm_resident_gtt: u64,
    pub drm_resident_cpu: u64,
    pub drm_purgeable_vram: u64,
    pub drm_purgeable_gtt: u64,
    pub drm_purgeable_cpu: u64,
    pub gfx: i64, // ns, %
    pub compute: i64, // ns, %
    pub dma: i64, // ns, %
    pub dec: i64, // ns, %
    pub enc: i64, // ns, %
    pub uvd_enc: i64, // ns, %
    pub vcn_jpeg: i64, // ns, %
    pub media: i64, // %
    pub total_dec: i64, // %
    pub total_enc: i64, // %
    pub vpe: i64, // ns, %
    pub vcn_unified: i64, // %, dec+enc
}

impl std::ops::Add for FdInfoUsage {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            cpu: self.cpu + other.cpu,
            vram_usage: self.vram_usage + other.vram_usage,
            gtt_usage: self.gtt_usage + other.gtt_usage,
            system_cpu_memory_usage: self.system_cpu_memory_usage + other.system_cpu_memory_usage,
            amd_evicted_vram: self.amd_evicted_vram + other.amd_evicted_vram,
            amd_requested_vram: self.amd_requested_vram + other.amd_requested_vram,
            amd_requested_gtt: self.amd_requested_gtt + other.amd_requested_gtt,
            drm_total_vram: self.drm_total_vram + other.drm_total_vram,
            drm_total_gtt: self.drm_total_gtt + other.drm_total_gtt,
            drm_total_cpu: self.drm_total_cpu + other.drm_total_cpu,
            drm_shared_vram: self.drm_shared_vram + other.drm_shared_vram,
            drm_shared_gtt: self.drm_shared_gtt + other.drm_shared_gtt,
            drm_shared_cpu: self.drm_shared_cpu + other.drm_shared_cpu,
            drm_resident_vram: self.drm_resident_vram + other.drm_resident_vram,
            drm_resident_gtt: self.drm_resident_gtt + other.drm_resident_gtt,
            drm_resident_cpu: self.drm_resident_cpu + other.drm_resident_cpu,
            drm_purgeable_vram: self.drm_purgeable_vram + other.drm_purgeable_vram,
            drm_purgeable_gtt: self.drm_purgeable_gtt + other.drm_purgeable_gtt,
            drm_purgeable_cpu: self.drm_purgeable_cpu + other.drm_purgeable_cpu,
            gfx: self.gfx + other.gfx,
            compute: self.compute + other.compute,
            dma: self.dma + other.dma,
            dec: self.dec + other.dec,
            enc: self.enc + other.enc,
            uvd_enc: self.uvd_enc + other.uvd_enc,
            vcn_jpeg: self.vcn_jpeg + other.vcn_jpeg,
            media: self.media + other.media,
            total_dec: self.total_dec + other.total_dec,
            total_enc: self.total_enc + other.total_enc,
            vpe: self.vpe + other.vpe,
            vcn_unified: self.vcn_unified + other.vcn_unified,
        }
    }
}

impl FdInfoUsage {
    const KIB: usize = " KiB".len();

    pub fn id_parse(s: &str) -> Option<usize> {
        const LEN: usize = "drm-client-id:\t".len();
        s.get(LEN..)?.parse().ok()
    }

    pub fn drm_memory_stat_parse(&mut self, line: &str) {
        enum DrmMemoryType {
            Total,
            Shared,
            Resident,
            Purgeable,
        }

        enum DrmMemoryRegion {
            Cpu,
            Vram,
            Gtt,
        }

        let Some((mem_region, size)) = line.split_once('\t') else { return };
        let (mem_type, region) = {
            const MEM_REGION_PREFIX: usize = "drm-".len();
            let Some(mem_region) = mem_region.get(MEM_REGION_PREFIX..) else { return };
            let Some((mem_type, region)) = mem_region.split_once('-') else { return };

            let mem_type = match mem_type {
                "total" => DrmMemoryType::Total,
                "shared" => DrmMemoryType::Shared,
                "resident" => DrmMemoryType::Resident,
                "purgeable" => DrmMemoryType::Purgeable,
                _ => return,
            };
            let region = match region {
                "cpu:" => DrmMemoryRegion::Cpu,
                "vram:" => DrmMemoryRegion::Vram,
                "gtt:" => DrmMemoryRegion::Gtt,
                _ => return,
            };

            (mem_type, region)
        };

        let size = {
            let Some((val, unit)) = size.split_once(' ') else { return };
            let shift = if unit == "MiB" { 10 } else { 0 };

            let Some(size) = val.parse::<u64>()
                .ok()
                .map(|v| v << shift) else { return };

            size
        };

        match (mem_type, region) {
            (DrmMemoryType::Total, DrmMemoryRegion::Cpu) => self.drm_total_cpu += size,
            (DrmMemoryType::Total, DrmMemoryRegion::Vram) => self.drm_total_vram += size,
            (DrmMemoryType::Total, DrmMemoryRegion::Gtt) => self.drm_total_gtt += size,
            (DrmMemoryType::Shared, DrmMemoryRegion::Cpu) => self.drm_shared_cpu += size,
            (DrmMemoryType::Shared, DrmMemoryRegion::Vram) => self.drm_shared_vram += size,
            (DrmMemoryType::Shared, DrmMemoryRegion::Gtt) => self.drm_shared_gtt += size,
            (DrmMemoryType::Resident, DrmMemoryRegion::Cpu) => self.drm_resident_cpu += size,
            (DrmMemoryType::Resident, DrmMemoryRegion::Vram) => self.drm_resident_vram += size,
            (DrmMemoryType::Resident, DrmMemoryRegion::Gtt) => self.drm_resident_gtt += size,
            (DrmMemoryType::Purgeable, DrmMemoryRegion::Cpu) => self.drm_purgeable_cpu += size,
            (DrmMemoryType::Purgeable, DrmMemoryRegion::Vram) => self.drm_purgeable_vram += size,
            (DrmMemoryType::Purgeable, DrmMemoryRegion::Gtt) => self.drm_purgeable_gtt += size,
        }
    }

    pub fn mem_usage_parse(&mut self, s: &str) {
        const PRE: usize = "drm-memory-xxxx:\t".len(); // "vram:" or "gtt: " or "cpu: "
        const KIB: usize = " KiB".len();
        const MEM_TYPE: std::ops::Range<usize> = {
            const PRE_LEN: usize = "drm-memory-".len();

            PRE_LEN..(PRE_LEN+5)
        };

        let Some(usage) = s.get(PRE..s.len()-KIB).and_then(|s| s.parse::<u64>().ok()) else { return };
        let Some(mem_type) = s.get(MEM_TYPE) else { return };

        match mem_type {
            "vram:" => self.vram_usage += usage,
            "gtt: " => self.gtt_usage += usage,
            "cpu: " => self.system_cpu_memory_usage += usage, // from Linux Kernel v6.4
            _ => {},
        };
    }

    pub fn engine_parse(&mut self, s: &str) {
        const PRE: usize = "drm-engine-".len();
        const NS: usize = " ns".len();
        let Some(pos) = s.find('\t') else { return };

        let Some(ns) = s.get(pos+1..s.len()-NS).and_then(|s| s.parse::<i64>().ok()) else { return };
        let Some(s) = s.get(PRE..pos) else { return };

        match s {
            "gfx:" => self.gfx += ns,
            "compute:" => self.compute += ns,
            "dma:" => self.dma += ns,
            "dec:" => self.dec += ns,
            "enc:" => self.enc += ns,
            "enc_1:" => self.uvd_enc += ns,
            "jpeg:" => self.vcn_jpeg += ns,
            "vpe:" => self.vpe += ns,
            _ => {},
        };
    }

    pub fn evicted_vram_parse(&mut self, s: &str) {
        enum EvictedVramType {
            Vram,
        }

        impl EvictedVramType {
            const PRE_LEN: usize = "amd-evicted-".len();
            const VRAM_TYPE: std::ops::Range<usize> = Self::PRE_LEN..(Self::PRE_LEN+4);

            fn from_line(s: &str) -> Option<Self> {
                match s.get(Self::VRAM_TYPE)? {
                    "vram" => Some(Self::Vram),
                    _ => None
                }
            }

            const fn vram_pos(&self) -> usize {
                match self {
                    Self::Vram => Self::PRE_LEN + "vram:\t".len(),
                }
            }
        }

        let Some(vram_type) = EvictedVramType::from_line(s) else { return };
        let Some(m) = s.get(vram_type.vram_pos()..s.len()-Self::KIB)
            .and_then(|m| m.parse::<u64>().ok()) else { return };

        match vram_type {
            EvictedVramType::Vram => self.amd_evicted_vram += m,
        }
    }

    pub fn requested_vram_parse(&mut self, s: &str) {
        enum RequestedVramType {
            Vram,
            Gtt,
        }

        impl RequestedVramType {
            const PRE_LEN: usize = "amd-requested-".len();
            const VRAM_TYPE: std::ops::Range<usize> = Self::PRE_LEN..(Self::PRE_LEN+4);

            fn from_line(s: &str) -> Option<Self> {
                match s.get(Self::VRAM_TYPE)? {
                    "vram" => Some(Self::Vram),
                    "gtt:" => Some(Self::Gtt),
                    _ => None
                }
            }

            const fn vram_pos(&self) -> usize {
                match self {
                    Self::Vram => Self::PRE_LEN + "vram:\t".len(),
                    Self::Gtt => Self::PRE_LEN + "gtt:\t".len(),
                }
            }
        }

        let Some(vram_type) = RequestedVramType::from_line(s) else { return };
        let Some(m) = s.get(vram_type.vram_pos()..s.len()-Self::KIB)
            .and_then(|m| m.parse::<u64>().ok()) else { return };

        match vram_type {
            RequestedVramType::Vram => self.amd_requested_vram += m,
            RequestedVramType::Gtt => self.amd_requested_gtt += m,
        }
    }

    pub fn calc_usage(
        &self,
        pre_stat: &Self,
        pre_cpu_time: f32,
        cur_cpu_time: f32,
        interval: &Duration,
        has_vcn: bool,
        has_vcn_unified: bool,
    ) -> Self {
        let [gfx, compute, dma, dec, enc, uvd_enc, vcn_jpeg, vpe] = {
            [
                (pre_stat.gfx, self.gfx),
                (pre_stat.compute, self.compute),
                (pre_stat.dma, self.dma),
                (pre_stat.dec, self.dec),
                (pre_stat.enc, self.enc),
                (pre_stat.uvd_enc, self.uvd_enc),
                (pre_stat.vcn_jpeg, self.vcn_jpeg),
                (pre_stat.vpe, self.vpe),
            ]
            .map(|(pre, cur)| stat::diff_usage(pre, cur, interval))
        };

        /*
            From VCN4, the encoding queue and decoding queue have been unified.
            The AMDGPU driver handles both decoding and encoding as contexts for the encoding engine.
        */
        let [total_dec, total_enc, media, vcn_unified] = if has_vcn_unified {
            let media = (vcn_jpeg + enc) / 2;

            [0, 0, media, dec+enc]
        } else if has_vcn {
            let total_dec = (dec + vcn_jpeg) / 2;
            let media = (dec + vcn_jpeg + enc) / 3;

            [total_dec, enc, media, 0]
        } else {
            let total_enc = (enc + uvd_enc) / 2;
            let media = (dec + enc + uvd_enc) / 3;

            [dec, total_enc, media, 0]
        };

        let cpu = {
            let tmp = cur_cpu_time - pre_cpu_time;

            (tmp * 100.0 / interval.as_secs_f32()).ceil() as i64
        };

        Self {
            cpu,
            vram_usage: self.vram_usage,
            gtt_usage: self.gtt_usage,
            system_cpu_memory_usage: self.system_cpu_memory_usage,
            amd_evicted_vram: self.amd_evicted_vram,
            amd_requested_vram: self.amd_requested_vram,
            amd_requested_gtt: self.amd_requested_gtt,
            drm_total_vram: self.drm_total_vram,
            drm_total_gtt: self.drm_total_gtt,
            drm_total_cpu: self.drm_total_cpu,
            drm_shared_vram: self.drm_shared_vram,
            drm_shared_gtt: self.drm_shared_gtt,
            drm_shared_cpu: self.drm_shared_cpu,
            drm_resident_vram: self.drm_resident_vram,
            drm_resident_gtt: self.drm_resident_gtt,
            drm_resident_cpu: self.drm_resident_cpu,
            drm_purgeable_vram: self.drm_purgeable_vram,
            drm_purgeable_gtt: self.drm_purgeable_gtt,
            drm_purgeable_cpu: self.drm_purgeable_cpu,
            gfx,
            compute,
            dma,
            dec,
            enc,
            uvd_enc,
            vcn_jpeg,
            media,
            total_dec,
            total_enc,
            vpe,
            vcn_unified,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, PartialOrd)]
pub struct ProcUsage {
    pub pid: i32,
    pub name: Arc<String>,
    pub ids_count: usize,
    pub usage: FdInfoUsage,
    pub is_kfd_process: bool,
}

#[derive(Clone, Default)]
pub struct FdInfoStat {
    pub pre_proc_usage_map: HashMap<i32, (FdInfoUsage, f32, Arc<String>)>,
    pub drm_client_ids: HashSet<usize>,
    pub proc_usage: Vec<ProcUsage>,
    pub interval: Duration,
    pub has_vcn: bool,
    pub has_vcn_unified: bool,
    pub has_vpe: bool,
}

impl FdInfoStat {
    fn get_cpu_time<P: AsRef<Path>>(&mut self, path: P) -> f32 {
        const OFFSET: usize = 3;
        // ref: https://manpages.org/proc/5
        const UTIME: usize = 14 - OFFSET;
        const HZ: f32 = 100.0;
        let Ok(s) = std::fs::read_to_string(path) else { return 0.0 };
        let Some(pos) = s.rfind(')') else { return 0.0 };
        let Some(s) = s.get(pos+2..) else { return 0.0 };
        let mut split = s.split_whitespace().skip(UTIME);
        let [utime, stime] = [split.next(), split.next()]
            .map(|t| t.and_then(|tt| tt.parse::<f32>().ok()).unwrap_or(0.0));

        // ref: https://stackoverflow.com/questions/16726779/how-do-i-get-the-total-cpu-usage-of-an-application-from-proc-pid-stat
        // sec = (tick + tick) / HZ
        (utime + stime) / HZ
    }

    fn get_proc_usage(&mut self, proc_info: &ProcInfo) {
        let pid = proc_info.pid;
        let mut stat = FdInfoUsage::default();
        let mut buf = String::with_capacity(2048);
        let mut ids_count = 0usize;
        let mut path = PathBuf::with_capacity(24);

        path.push("/proc");
        path.push(pid.to_string());

        if !path.exists() {
            self.pre_proc_usage_map.remove(&pid);
            return;
        }

        path.push("fdinfo");

        for fd in &proc_info.fds {
            buf.clear();

            {
                path.push(fd.to_string());
                let Ok(mut f) = fs::File::open(&path) else { continue };
                if f.read_to_string(&mut buf).is_err() { continue }
                path.pop(); // fd
            }

            let mut lines = buf.lines().skip_while(|l| !l.starts_with("drm-client-id"));
            if let Some(id) = lines.next().and_then(FdInfoUsage::id_parse) {
                ids_count += 1;
                if !self.drm_client_ids.insert(id) { continue }
            } else {
                continue;
            }

            for l in lines {
                let Some(s) = l.get(0..10) else { continue };

                match s {
                    "drm-memory" => stat.mem_usage_parse(l),
                    "drm-engine" => stat.engine_parse(l),
                    "amd-evicte" => stat.evicted_vram_parse(l),
                    "amd-reques" => stat.requested_vram_parse(l),
                    "drm-total-" |
                    "drm-shared" |
                    "drm-reside" |
                    "drm-purgea" => stat.drm_memory_stat_parse(l),
                    _ => {},
                }
            }
        }

        let name = proc_info.name.clone();
        let cur_cpu_time = {
            path.pop(); // fdinfo
            path.push("stat");
            self.get_cpu_time(&path)
        };

        let usage = if let Some((pre_stat, pre_cpu_time, _)) = self.pre_proc_usage_map.get_mut(&pid) {
            // ns -> %
            let usage_per = stat.calc_usage(
                pre_stat,
                *pre_cpu_time,
                cur_cpu_time,
                &self.interval,
                self.has_vcn,
                self.has_vcn_unified,
            );
            *pre_stat = stat;
            *pre_cpu_time = cur_cpu_time;

            usage_per
        } else {
            let [
                vram_usage,
                gtt_usage,
                system_cpu_memory_usage,
                amd_evicted_vram,
                amd_requested_vram,
                amd_requested_gtt,
                drm_total_vram,
                drm_total_gtt,
                drm_total_cpu,
                drm_shared_vram,
                drm_shared_gtt,
                drm_shared_cpu,
                drm_resident_vram,
                drm_resident_gtt,
                drm_resident_cpu,
                drm_purgeable_vram,
                drm_purgeable_gtt,
                drm_purgeable_cpu,
            ] = [
                stat.vram_usage,
                stat.gtt_usage,
                stat.system_cpu_memory_usage,
                stat.amd_evicted_vram,
                stat.amd_requested_vram,
                stat.amd_requested_gtt,
                stat.drm_total_vram,
                stat.drm_total_gtt,
                stat.drm_total_cpu,
                stat.drm_shared_vram,
                stat.drm_shared_gtt,
                stat.drm_shared_cpu,
                stat.drm_resident_vram,
                stat.drm_resident_gtt,
                stat.drm_resident_cpu,
                stat.drm_purgeable_vram,
                stat.drm_purgeable_gtt,
                stat.drm_purgeable_cpu,
            ];

            self.pre_proc_usage_map.insert(pid, (stat, cur_cpu_time, name.clone()));

            FdInfoUsage {
                vram_usage,
                gtt_usage,
                system_cpu_memory_usage,
                amd_evicted_vram,
                amd_requested_vram,
                amd_requested_gtt,
                drm_total_vram,
                drm_total_gtt,
                drm_total_cpu,
                drm_shared_vram,
                drm_shared_gtt,
                drm_shared_cpu,
                drm_resident_vram,
                drm_resident_gtt,
                drm_resident_cpu,
                drm_purgeable_vram,
                drm_purgeable_gtt,
                drm_purgeable_cpu,
                ..Default::default()
            }
        };

        self.proc_usage.push(ProcUsage {
            pid,
            name,
            ids_count,
            usage,
            is_kfd_process: proc_info.is_kfd_proc,
        });
    }

    pub fn update_proc_usage(&mut self, proc_index: &[ProcInfo]) {
        self.proc_usage.clear();
        self.drm_client_ids.clear();

        // If a process disappears from proc_index while its usage remains in pre_proc_usage_map,
        // it will persist in pre_proc_usage_map and needs to be removed
        if proc_index.len() < self.pre_proc_usage_map.len() {
            let mut path = PathBuf::with_capacity(16);
            path.push("/proc");
            self.pre_proc_usage_map.retain(|&pid, _| {
                path.push(pid.to_string());

                let b = path.exists();

                path.pop(); // pid

                b
            });
        }

        for pu in proc_index {
            self.get_proc_usage(pu);
        }
    }

    pub fn fold_fdinfo_usage(&self) -> (FdInfoUsage, bool, bool, bool) {
        let proc_usage = self.proc_usage
            .iter()
            .fold(FdInfoUsage::default(), |acc, pu| acc + pu.usage);

        (proc_usage, self.has_vcn, self.has_vcn_unified, self.has_vpe)
    }

    pub fn fold_fdinfo_usage_without_self_proc(&self) -> (FdInfoUsage, bool, bool, bool) {
        let proc_usage = self.proc_usage
            .iter()
            .filter(|pu| pu.pid != *PID)
            .fold(FdInfoUsage::default(), |acc, pu| acc + pu.usage);

        (proc_usage, self.has_vcn, self.has_vcn_unified, self.has_vpe)
    }

/*
    pub fn no_process_using_vram(&self) -> bool {
        const EXCLUDE_PROC_NAMES: &[&str] = &[
            "amdgpu_top",
            "steamwebhelper",
            "explorer.exe",
        ];

        self
            .proc_usage
            .iter()
            .filter(|pu| !EXCLUDE_PROC_NAMES.contains(&pu.name.as_str()))
            .all(|pu| (pu.usage.vram_usage >> 10) == 0)
    }
*/

    pub fn has_kfd_process(&self) -> bool {
        self
            .proc_usage
            .iter()
            .any(|pu| pu.is_kfd_process)
    }

    pub(crate) fn self_proc_using_dgpu(&self) -> bool {
        let Some((pre_self_proc, _, _)) = self
            .pre_proc_usage_map
            .get(&PID) else { return false };

        // Threshold: 1MiB
        pre_self_proc.vram_usage > 1024
            && (pre_self_proc.gfx > 0 || pre_self_proc.compute > 0 || pre_self_proc.dma > 0) // ns
    }
}

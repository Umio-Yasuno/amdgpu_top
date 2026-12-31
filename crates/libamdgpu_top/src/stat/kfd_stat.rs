use std::fs;
use std::sync::Arc;
use std::path::{Path, PathBuf};
use std::collections::HashMap;

use crate::DevicePath;
use crate::stat::FdInfoUsage;

const KFD_PROC_DIR: &str = "/sys/class/kfd/kfd/proc/";

#[derive(Debug, Clone)]
pub struct KfdStat {
    pub gpu_id: u32,
    pub cu_count: u32,
    pub procs: Vec<KfdProcStat>,
}

#[derive(Debug, Clone)]
pub struct KfdProcStat {
    pub pid: i32,
    pub proc_name: Arc<String>,
    pub vram_usage: u64,
    pub cu_occupancy_path: PathBuf,
    pub cu_occupancy: CuOccupancy,
    pub cu_occupancy_per: CuOccupancyPercent,
    // pub sdma: // Only gfx942 (MI300A/X, MI325X) supports SDMA activity
}

#[derive(Debug, Clone)]
pub struct CuOccupancy {
    pub min: u32,
    pub max: u32,
    pub acc: u32,
    pub count: u32,
}

#[derive(Debug, Clone)]
pub struct CuOccupancyPercent {
    pub min: u32,
    pub max: u32,
    pub avg: u32,
}

impl CuOccupancy {
    fn new() -> Self {
        Self {
            min: 0,
            max: 0,
            acc: 0,
            count: 0,
        }
    }

    pub fn add(&mut self, val: u32) {
        self.min = if self.count == 0 {
            val
        } else {
            self.min.min(val)
        };
        self.max = self.max.max(val);
        self.acc = self.acc.saturating_add(val);
        self.count += 1;
    }

    fn avg(&self) -> Option<u32> {
        self.acc.checked_div(self.count)
    }

    pub fn calc_usage(&self, cu_count: u32) -> Option<CuOccupancyPercent> {
        Some(CuOccupancyPercent {
            min: self.min.checked_mul(100)?.checked_div(cu_count)?,
            max: self.max.checked_mul(100)?.checked_div(cu_count)?,
            avg: self.avg()?.checked_mul(100)?.checked_div(cu_count)?,
        })
    }
}

impl CuOccupancyPercent {
    fn new() -> Self {
        Self {
            min: 0,
            max: 0,
            avg: 0,
        }
    }
}

/*
#[derive(Debug, Clone)]
pub struct KfdQueue {}

#[derive(Debug, Clone)]
#[repr(u8)]
pub enum KfdQueueType {
    KFD_QUEUE_TYPE_COMPUTE,
    KFD_QUEUE_TYPE_SDMA,
    KFD_QUEUE_TYPE_HIQ,
    KFD_QUEUE_TYPE_SDMA_XGMI,
    KFD_QUEUE_TYPE_SDMA_BY_ENG_ID,
    KFD_QUEUE_TYPE_MAX,
}
*/

impl KfdStat {
    pub fn new(gpu_id: u32) -> Self {
        Self {
            gpu_id,
            cu_count: 0,
            procs: Vec::new(),
        }
    }

    pub fn from_device_path(device_path: &DevicePath) -> Option<Self> {
        let drm_render_minor = device_path.drm_render_minor_u32()?;
        let dirs = fs::read_dir("/sys/class/kfd/kfd/topology/nodes/").ok()?;

        'node: for dir_entry in dirs.flatten() {
            let mut gpu_id: Option<u32> = None;
            let mut simd_count: u32 = 0;
            let mut simd_per_cu: u32 = 0;

            let node_path = dir_entry.path();
            let Ok(s) = fs::read_to_string(node_path.join("properties")) else {
                continue
            };
            let lines = s.lines();

            for l in lines {
                let Some((k, v)) = l.split_once(' ') else { continue };

                match k {
                    "cpu_cores_count" => if v != "0" {
                        continue 'node;
                    },
                    "simd_count" => if let Ok(v) = v.parse::<u32>() {
                        simd_count = v;
                    },
                    "simd_per_cu" => if let Ok(v) = v.parse::<u32>() {
                        simd_per_cu = v;
                    },
                    "drm_render_minor" => if v
                        .parse::<u32>()
                        .ok()
                        .is_some_and(|v| v == drm_render_minor)
                    {
                        gpu_id = fs::read_to_string(node_path.join("gpu_id"))
                            .ok()
                            .and_then(|s| s.trim().parse::<u32>().ok());
                    },
                    _ => {},
                }
            }

            if simd_count == 0 || simd_per_cu == 0 {
                continue;
            }

            let cu_count = simd_count / simd_per_cu;

            if let Some(gpu_id) = gpu_id {
                return Some(Self {
                    gpu_id,
                    cu_count,
                    procs: Vec::new(),
                });
            }
        }

        None
    }

    pub fn update(&mut self) {
        let Ok(proc_dir) = fs::read_dir(KFD_PROC_DIR) else { return };
        self.procs.clear();

        for dir_entry in proc_dir {
            let Ok(dir_entry) = dir_entry else { continue };
            let proc_path = dir_entry.path();
            let Some(pid) = dir_entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<i32>().ok()) else { continue };

            let has_queue = Self::has_queue(&proc_path, self.gpu_id);

            if !has_queue { continue; }

            let vram_path = proc_path.join(format!("vram_{}", self.gpu_id));
            let Some(vram_usage) = fs::read_to_string(vram_path)
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok()) else { continue };

            self.procs.push(KfdProcStat {
                pid: pid.clone(),
                proc_name: Arc::new(String::new()),
                vram_usage,
                cu_occupancy_path: proc_path.join(format!("stats_{}/cu_occupancy", self.gpu_id)),
                cu_occupancy: CuOccupancy::new(),
                cu_occupancy_per: CuOccupancyPercent::new(),
            });
        }
    }

    fn has_queue(kfd_proc_path: impl AsRef<Path>, gpu_id: u32) -> bool {
        let queues_path = kfd_proc_path.as_ref().join("queues");
        let Ok(queues_dir) = fs::read_dir(queues_path) else { return false };

        for dir_entry in queues_dir {
            let Ok(dir_entry) = dir_entry else { continue };
            let q_path = dir_entry.path();
            let Ok(q_gpu_id) = fs::read_to_string(q_path.join("gpuid")) else { continue };
            let Ok(q_gpu_id) = q_gpu_id.trim().parse::<u32>() else { continue };

            if q_gpu_id == gpu_id {
                return true;
            }
        }

        false
    }

    pub fn update_kfd_proc_cu_occupancy(&mut self) {
        for k_p in self.procs.iter_mut() {
            let Some(cu_occupancy) = fs::read_to_string(&k_p.cu_occupancy_path)
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok()) else { continue };

            k_p.cu_occupancy.add(cu_occupancy);
        }
    }

    pub fn calc_cu_occupancy_percent(&mut self) {
        for k_p in self.procs.iter_mut() {
            if let Some(v) = k_p.cu_occupancy.calc_usage(self.cu_count) {
                k_p.cu_occupancy_per = v;
            }
        }
    }

    pub fn update_kfd_proc_name(&mut self, pre_proc_usage_map: &HashMap<i32, (FdInfoUsage, f32, Arc<String>)>) {
        for kfd_proc in self.procs.iter_mut() {
            let Some((_, _, name)) = pre_proc_usage_map
                .get(&kfd_proc.pid) else { continue };

            kfd_proc.proc_name = name.clone();
        }
    }
}

use std::fmt::{self, Write};

use libamdgpu_top::stat::{KfdStat};

const PROC_NAME_LEN: usize = 16;
const PID_MAX_LEN: usize = 7; // 2^22

use crate::AppTextView;

impl AppTextView {
    pub fn print_kfd_stat(
        &mut self,
        stat: &KfdStat,
    ) -> Result<(), fmt::Error> {
        self.text.clear();

        if stat.procs.is_empty() {
            return Ok(())
        }

        writeln!(
            self.text.buf,
            " {proc_name:<PROC_NAME_LEN$}|{pid:^PID_MAX_LEN$}|{vram:^6}|{cu_occ}|",
            proc_name = "Name",
            pid = "PID",
            vram = "VRAM",
            cu_occ = "CU Occupancy min/ avg/ max"
        )?;

        for k in &stat.procs {
            let cu_occ = format!(
                "{min:>3}%/{avg:>3}%/{max:>3}%",
                min = k.cu_occupancy_per.min,
                avg = k.cu_occupancy_per.avg,
                max = k.cu_occupancy_per.max,
            );
            writeln!(
                self.text.buf,
                " {proc_name:<PROC_NAME_LEN$}|{pid:>7}|{vram:>5}M|{cu_occ:>26}|",
                proc_name = k.proc_name,
                pid = k.pid,
                vram = k.vram_usage >> 20,
            )?;
        }

        Ok(())
    }
}

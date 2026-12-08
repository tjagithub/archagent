//! How much work the machine has room for. Pure policy; the daemon samples the numbers.

/// Below this share of free memory, work is refused and no daemon is started.
pub const CRITICAL_FREE_PCT: u8 = 5;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Headroom {
    pub cores: usize,
    /// One-minute load average of the whole machine.
    pub load: f64,
    /// Share of memory that is free or reclaimable, when the platform reports it.
    pub mem_free_pct: Option<u8>,
}

impl Headroom {
    pub fn critical(&self) -> bool {
        self.mem_free_pct.is_some_and(|p| p < CRITICAL_FREE_PCT)
    }
}

/// Checks that may run at once: idle cores not used by other processes, scaled down as memory runs low.
/// `own` is the number of our checks running now; they count in the load but leave room for themselves.
pub fn allowed(max: usize, own: usize, h: &Headroom) -> usize {
    let max = max.max(1);
    let others = (h.load - own as f64).max(0.0);
    let cpu = (h.cores as f64 - others).round().max(1.0) as usize;
    let mem = match h.mem_free_pct {
        Some(p) if p < 10 => 1,
        Some(p) if p < 20 => max / 4,
        Some(p) if p < 30 => max / 2,
        _ => max,
    };
    cpu.min(mem).clamp(1, max)
}

//! How busy each core of the processor is.
use crate::gpu::late;
use std::sync::OnceLock;
use windows::core::{s, w};

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`. The time of the system holds the idle time as well.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Core {
    idle: i64,
    system: i64,
    user: i64,
    _others: [i64; 2],
    _count: u32,
}
type Query = unsafe extern "system" fn(u32, *mut Core, u32, *mut u32) -> i32;

#[derive(Default)]
pub struct Cores(Vec<(i64, i64)>);
impl Cores {
    /// Since the last time, 0 to 1 for each.
    pub fn sample(&mut self) -> Vec<f32> {
        static QUERY: OnceLock<Option<Query>> = OnceLock::new();
        #[allow(clippy::missing_transmute_annotations)]
        let query = QUERY.get_or_init(|| late(w!("ntdll.dll"), s!("NtQuerySystemInformation")).ok().map(|f| unsafe { std::mem::transmute(f) }));
        let Some(query) = query else { return vec![] };
        let mut all = [Core::default(); 64];
        let mut size = 0;
        if unsafe { query(8, all.as_mut_ptr(), size_of_val(&all) as u32, &mut size) } < 0 {
            return vec![];
        }
        let now: Vec<_> = all[..(size as usize / size_of::<Core>()).min(64)].iter().map(|c| (c.idle, c.system + c.user)).collect();
        let was = std::mem::replace(&mut self.0, now);
        self.0.iter().enumerate().map(|(i, n)| was.get(i).map_or(0.0, |w| share(*w, *n))).collect()
    }
}
fn share(was: (i64, i64), now: (i64, i64)) -> f32 {
    let (idle, all) = (now.0 - was.0, now.1 - was.1);
    if all <= 0 {
        return 0.0;
    }
    (1.0 - idle as f32 / all as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_not_idle_is_busy() {
        assert_eq!(super::share((0, 0), (75, 100)), 0.25);
        assert_eq!(super::share((5, 5), (5, 5)), 0.0);
        assert_eq!(super::share((0, 0), (101, 100)), 0.0);
    }
}

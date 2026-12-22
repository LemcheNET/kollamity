//! How busy this computer is, from `/proc` and `/sys`. What cannot be read is `None`, never zero.

use std::{fs, path::Path};

/// One reading. Loads are in percent, memory in bytes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    /// Load of all processors. `None` on the first reading, which has nothing to compare with.
    pub cpu: Option<u64>,
    /// Memory used and in all.
    pub ram: Option<(u64, u64)>,
    /// Load of the busiest AMD graphics card.
    pub gpu: Option<u64>,
    /// Memory of the AMD graphics cards, used and in all.
    pub vram: Option<(u64, u64)>,
}

/// Remembers the last reading, because the processor's counters only grow.
#[derive(Debug, Default)]
pub struct Meters {
    last: Option<(u64, u64)>,
}

impl Meters {
    /// Reads everything.
    pub fn read(&mut self) -> Reading {
        let now = fs::read_to_string("/proc/stat").ok().and_then(|text| ticks(&text));
        let cpu = self.last.zip(now).and_then(|(last, now)| busy(last, now));
        self.last = now;
        let ram = fs::read_to_string("/proc/meminfo").ok().and_then(|text| memory(&text));
        let (gpu, vram) = cards(Path::new("/sys/class/drm"));
        Reading { cpu, ram, gpu, vram }
    }
}

/// Idle and total ticks since the computer started.
fn ticks(stat: &str) -> Option<(u64, u64)> {
    // The last two of the ten fields are already counted in the first two.
    let fields = stat.lines().next()?.split_whitespace().skip(1).take(8);
    let fields: Vec<u64> = fields.map(|field| field.parse().ok()).collect::<Option<_>>()?;
    Some((fields.get(3)? + fields.get(4)?, fields.iter().sum()))
}

fn busy(last: (u64, u64), now: (u64, u64)) -> Option<u64> {
    let total = now.1.checked_sub(last.1).filter(|total| *total > 0)?;
    let idle = now.0.saturating_sub(last.0).min(total);
    Some((total - idle) * 100 / total)
}

fn memory(meminfo: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        let line = meminfo.lines().find_map(|line| line.strip_prefix(name))?;
        line.split_whitespace().next()?.parse::<u64>().ok().map(|kib| kib * 1024)
    };
    let total = field("MemTotal:")?;
    Some((total.saturating_sub(field("MemAvailable:")?), total))
}

fn cards(drm: &Path) -> (Option<u64>, Option<(u64, u64)>) {
    let (mut load, mut memory) = (None, None);
    for card in fs::read_dir(drm).into_iter().flatten().flatten() {
        let name = card.file_name().to_string_lossy().into_owned();
        if !name.strip_prefix("card").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())) {
            continue; // An output of a card, such as card1-DP-1.
        }
        let number = |file: &str| -> Option<u64> {
            fs::read_to_string(card.path().join("device").join(file)).ok()?.trim().parse().ok()
        };
        load = load.max(number("gpu_busy_percent"));
        if let Some(found) = number("mem_info_vram_used").zip(number("mem_info_vram_total")) {
            let sum: (u64, u64) = memory.unwrap_or_default();
            memory = Some((sum.0 + found.0, sum.1 + found.1));
        }
    }
    (load, memory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processors() {
        let first = ticks("cpu  100 0 100 700 100 0 0 0 5 5\ncpu0 1").unwrap();
        assert_eq!(first, (800, 1000));
        assert_eq!(busy(first, (850, 1100)), Some(50));
        assert_eq!(busy(first, first), None);
    }

    #[test]
    fn memory_in_use() {
        let text = "MemTotal: 1000 kB\nMemFree: 1 kB\nMemAvailable: 400 kB\n";
        assert_eq!(memory(text), Some((600 * 1024, 1000 * 1024)));
        assert_eq!(memory("MemTotal: 1000 kB"), None);
    }

    #[test]
    fn graphics_cards_are_added_up_and_outputs_ignored() {
        let drm = tempfile::tempdir().unwrap();
        assert_eq!(cards(drm.path()), (None, None));
        for (card, load) in [("card0", "10"), ("card1", "70"), ("card1-DP-1", "99")] {
            let device = drm.path().join(card).join("device");
            fs::create_dir_all(&device).unwrap();
            for (file, text) in [
                ("gpu_busy_percent", load),
                ("mem_info_vram_used", "5"),
                ("mem_info_vram_total", "8"),
            ] {
                fs::write(device.join(file), format!("{text}\n")).unwrap();
            }
        }
        assert_eq!(cards(drm.path()), (Some(70), Some((10, 16))));
    }
}

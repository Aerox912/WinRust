//! Centered CPU, GPU, memory and network cards for AeroSpark's top panel.

use super::*;
use std::sync::Mutex;

const HISTORY: usize = 14;
const CARD_COUNT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Snapshot {
    cpu: u64,
    gpu: u64,
    ram: u64,
    down: u64,
    up: u64,
    cpu_history: [u64; HISTORY],
    gpu_history: [u64; HISTORY],
    ram_history: [u64; HISTORY],
    net_history: [u64; HISTORY],
}

impl Snapshot {
    const fn new() -> Self {
        Self {
            cpu: 0, gpu: 0, ram: 0, down: 0, up: 0,
            cpu_history: [0; HISTORY], gpu_history: [0; HISTORY],
            ram_history: [0; HISTORY], net_history: [0; HISTORY],
        }
    }
}

static SNAPSHOT: Mutex<Snapshot> = Mutex::new(Snapshot::new());
static CPU_LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);
static NET_LAST: Mutex<Rates> = Mutex::new(None);

fn record(history: &mut [u64; HISTORY], value: u64) {
    history.rotate_left(1);
    history[HISTORY - 1] = value;
}

/// Samples the existing topbar CPU, GPU, memory and network counters at the normal one-second widget tick.
pub(crate) fn poll() -> bool {
    if !crate::aerospark::enabled() { return false; }
    let cpu_now = cpu_times();
    let cpu = {
        let mut last = CPU_LAST.lock().unwrap();
        last.replace(cpu_now).map_or(0, |before| busy(before, cpu_now).min(100))
    };
    let gpu = u64::from(gpu_load().min(100));
    let ram = u64::from(mem_load().min(100));
    let (down, up) = net::rates(&mut NET_LAST.lock().unwrap(), net_octets()).unwrap_or((0, 0));
    let mut next = *SNAPSHOT.lock().unwrap();
    next.cpu = cpu;
    next.gpu = gpu;
    next.ram = ram;
    next.down = down;
    next.up = up;
    record(&mut next.cpu_history, cpu);
    record(&mut next.gpu_history, gpu);
    record(&mut next.ram_history, ram);
    record(&mut next.net_history, down.saturating_add(up));
    let mut current = SNAPSHOT.lock().unwrap();
    let changed = *current != next;
    *current = next;
    changed
}

fn card_layout(left: i32, right: i32, center: i32, desired: i32, gap: i32, count: usize) -> Option<(i32, i32)> {
    if count == 0 || right <= left {
        return None;
    }
    let n = i32::try_from(count).ok()?;
    let gaps = gap.max(0).saturating_mul(n - 1);
    let available = right - left;
    if available < gaps.saturating_add(n) { return None; }
    let card = ((available - gaps) / n).min(desired).max(1);
    let total = card * n + gaps;
    let start = (center - total / 2).clamp(left, right - total);
    Some((start, card))
}

unsafe fn graph(dc: HDC, area: RECT, samples: &[u64; HISTORY], color: u32, fixed_max: Option<u64>) {
    let count = samples.len() as i32;
    let gap = sc(2).max(1);
    let width = (area.right - area.left).max(1);
    let pitch = (width / count).max(1);
    let bar_w = (pitch - gap).max(1);
    let height = (area.bottom - area.top).max(1);
    let max = fixed_max.unwrap_or_else(|| samples.iter().copied().max().unwrap_or(0)).max(1);
    for (i, &sample) in samples.iter().enumerate() {
        let ratio = sample as f32 / max as f32;
        let bar_h = (height as f32 * ratio).round() as i32;
        let bar_h = bar_h.clamp(sc(2).min(height), height);
        let left = area.left + i as i32 * pitch;
        let shade = mix(pal().dim, color, 0.22 + ratio * 0.78);
        fill(dc, RECT { left, top: area.bottom - bar_h, right: left + bar_w, bottom: area.bottom }, shade, sc(2));
    }
}

/// Paints four compact cards centered between the left Start button and the panel's native right-side controls.
pub(crate) unsafe fn paint(dc: HDC, left: i32, right: i32, center: i32, top: i32, bottom: i32) {
    let snap = *SNAPSHOT.lock().unwrap();
    let gap = sc(8);
    let Some((start, card_w)) = card_layout(left, right, center, sc(136), gap, CARD_COUNT) else { return };
    if card_w < sc(58) {
        return;
    }
    let card_h = (bottom - top - sc(4)).max(1);
    let card_top = top + sc(2);
    let card_bottom = card_top + card_h;
    let cards = [
        ("CPU", format!("{}%", snap.cpu), &snap.cpu_history, rgb(195, 145, 255)),
        ("GPU", format!("{}%", snap.gpu), &snap.gpu_history, rgb(91, 220, 207)),
        ("RAM", format!("{}%", snap.ram), &snap.ram_history, rgb(246, 139, 198)),
        ("NET", format!("↓{} ↑{}", format_rate(snap.down, NetUnit::Auto), format_rate(snap.up, NetUnit::Auto)), &snap.net_history, rgb(113, 190, 255)),
    ];
    let [_, small, _, _] = bar_fonts();
    let old = SelectObject(dc, small);
    for (i, (label, value, history, color)) in cards.iter().enumerate() {
        let x = start + i as i32 * (card_w + gap);
        let card = RECT { left: x, top: card_top, right: x + card_w, bottom: card_bottom };
        let surface = mix(pal().bg, pal().hover, 0.72);
        fill(dc, card, surface, sc(9));
        let accent = RECT { left: x + sc(7), top: card_top + sc(6), right: x + sc(9), bottom: card_bottom - sc(6) };
        fill(dc, accent, *color, sc(1));
        let pad = sc(13);
        let line = RECT { left: x + pad, top: card_top + sc(2), right: x + card_w - sc(7), bottom: card_top + sc(18) };
        text(dc, label, RECT { right: x + sc(43), ..line }, pal().dim, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        text(dc, value, RECT { left: x + sc(37), ..line }, pal().text, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        graph(dc, RECT { left: x + pad, top: card_top + sc(21), right: x + card_w - sc(7), bottom: card_bottom - sc(5) }, history, *color, (i < 3).then_some(100));
    }
    SelectObject(dc, old);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_rolls_and_keeps_newest_at_the_right() {
        let mut values = [0; HISTORY];
        for value in 1..=HISTORY as u64 + 2 {
            record(&mut values, value);
        }
        assert_eq!(values, [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
    }

    #[test]
    fn cards_center_in_the_available_region_and_shrink_to_fit() {
        assert_eq!(card_layout(100, 900, 500, 118, 8, CARD_COUNT), Some((252, 118)));
        assert_eq!(card_layout(100, 400, 850, 118, 8, CARD_COUNT), Some((100, 69)));
        assert_eq!(card_layout(100, 100, 500, 118, 8, CARD_COUNT), None);
        assert_eq!(card_layout(100, 110, 105, 118, 8, CARD_COUNT), None);
    }
}
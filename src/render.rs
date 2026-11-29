use crate::settings::Unit;
use tray_icon::Icon;

#[derive(Clone, Copy)]
pub enum Dir {
    Down,
    Up,
}

/// Short text for the icon (max 4 glyphs, e.g. "950K", "1.2M").
/// If a forced KB value no longer fits, it switches to M so the icon stays readable.
pub fn compact(bps: f64, unit: Unit) -> String {
    if unit == Unit::Mbit {
        // Megabits use decimal prefixes, like ISP plan numbers.
        let mbit = bps * 8.0 / 1_000_000.0;
        return if mbit < 0.995 {
            format!("{:.0}K", mbit * 1000.0)
        } else if mbit < 9.95 {
            format!("{:.1}M", mbit)
        } else if mbit < 999.5 {
            format!("{:.0}M", mbit)
        } else {
            format!("{:.1}G", mbit / 1000.0)
        };
    }

    let kb = bps / 1024.0;
    if unit != Unit::Mb && kb.round() < 1000.0 {
        return format!("{:.0}K", kb);
    }
    let mb = kb / 1024.0;
    if mb < 9.95 {
        format!("{:.1}M", mb)
    } else if mb < 999.5 {
        format!("{:.0}M", mb)
    } else {
        format!("{:.1}G", mb / 1024.0)
    }
}

/// Full text for the tooltip. Always honours the unit chosen in settings.
pub fn full(bps: f64, unit: Unit) -> String {
    if unit == Unit::Mbit {
        return format!("{:.2} Mbit/s", bps * 8.0 / 1_000_000.0);
    }

    let kb = bps / 1024.0;
    if unit == Unit::Mb || (unit == Unit::Auto && kb >= 1000.0) {
        format!("{:.2} MB/s", kb / 1024.0)
    } else {
        format!("{:.1} KB/s", kb)
    }
}

/// Human-readable data size for the usage totals in the tooltip.
pub fn bytes(n: u64) -> String {
    const K: f64 = 1024.0;
    let n = n as f64;
    if n < K {
        format!("{n:.0} B")
    } else if n < K * K {
        format!("{:.1} KB", n / K)
    } else if n < K * K * K {
        format!("{:.1} MB", n / (K * K))
    } else if n < K * K * K * K {
        format!("{:.2} GB", n / (K * K * K))
    } else {
        format!("{:.2} TB", n / (K * K * K * K))
    }
}

/// 3x5 pixel glyphs: five rows as 3-bit masks, plus glyph width.
fn glyph(c: char) -> ([u8; 5], usize) {
    match c {
        '0' => ([7, 5, 5, 5, 7], 3),
        '1' => ([2, 6, 2, 2, 7], 3),
        '2' => ([7, 1, 7, 4, 7], 3),
        '3' => ([7, 1, 7, 1, 7], 3),
        '4' => ([5, 5, 7, 1, 1], 3),
        '5' => ([7, 4, 7, 1, 7], 3),
        '6' => ([7, 4, 7, 5, 7], 3),
        '7' => ([7, 1, 1, 1, 1], 3),
        '8' => ([7, 5, 7, 5, 7], 3),
        '9' => ([7, 5, 7, 1, 7], 3),
        '.' => ([0, 0, 0, 0, 1], 1),
        'K' => ([5, 5, 6, 5, 5], 3),
        'M' => ([5, 7, 7, 5, 5], 3),
        'G' => ([7, 4, 5, 5, 7], 3),
        _ => ([0; 5], 3),
    }
}

/// Draw one centered line of text into an RGBA buffer.
fn draw(buf: &mut [u8], size: usize, text: &str, y: usize, sx: usize, sy: usize, rgb: [u8; 3]) {
    let glyphs: Vec<_> = text.chars().map(glyph).collect();
    let width: usize =
        glyphs.iter().map(|g| g.1 * sx).sum::<usize>() + glyphs.len().saturating_sub(1) * sx;
    let mut x = size.saturating_sub(width) / 2;
    for (rows, w) in glyphs {
        for (r, row) in rows.iter().enumerate() {
            for c in 0..w {
                if *row & (1u8 << (w - 1 - c)) == 0 {
                    continue;
                }
                for dy in 0..sy {
                    for dx in 0..sx {
                        let (px, py) = (x + c * sx + dx, y + r * sy + dy);
                        if px < size && py < size {
                            let i = (py * size + px) * 4;
                            buf[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                        }
                    }
                }
            }
        }
        x += (w + 1) * sx;
    }
}

/// Build the tray icon: one or two lines of text on a transparent background.
pub fn icon(lines: &[(String, Dir)], size: u32, light: bool) -> Icon {
    let size = size as usize;
    let mut buf = vec![0u8; size * size * 4];
    let two = lines.len() > 1;

    // Integer pixel scaling so text stays crisp. Height stretch is capped at 2x width.
    let sx = (size / 15).max(1);
    let sy = (if two { size / 11 } else { (size - 2) / 5 })
        .max(1)
        .min(2 * sx);
    let line_h = 5 * sy;
    let gap = sy;
    let total = if two { 2 * line_h + gap } else { line_h };
    let mut y = size.saturating_sub(total) / 2;

    for (text, dir) in lines {
        let rgb = match (dir, light) {
            (Dir::Down, false) => [255, 255, 255],
            (Dir::Down, true) => [20, 20, 20],
            (Dir::Up, false) => [255, 196, 87],
            (Dir::Up, true) => [176, 96, 0],
        };
        draw(&mut buf, size, text, y, sx, sy, rgb);
        y += line_h + gap;
    }
    Icon::from_rgba(buf, size as u32, size as u32).expect("valid icon buffer")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_bytes_units() {
        assert_eq!(compact(1024.0, Unit::Auto), "1K");
        assert_eq!(compact(1024.0 * 1024.0, Unit::Auto), "1.0M");
        assert_eq!(compact(1024.0 * 1024.0 * 1024.0, Unit::Mb), "1.0G");
    }

    #[test]
    fn compact_mbit_uses_decimal_prefixes() {
        // 12.5 MB/s = 100 Mbit/s
        assert_eq!(compact(12_500_000.0, Unit::Mbit), "100M");
        // 1 MB/s = 8 Mbit/s
        assert_eq!(compact(1_000_000.0, Unit::Mbit), "8.0M");
    }

    #[test]
    fn full_mbit_uses_isp_units() {
        assert_eq!(full(12_500_000.0, Unit::Mbit), "100.00 Mbit/s");
        assert_eq!(full(125_000.0, Unit::Mbit), "1.00 Mbit/s");
    }

    #[test]
    fn full_bytes_units() {
        assert_eq!(full(512.0, Unit::Auto), "0.5 KB/s");
        assert_eq!(full(2.0 * 1024.0 * 1024.0, Unit::Mb), "2.00 MB/s");
    }

    #[test]
    fn byte_totals_are_readable() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1024), "1.0 KB");
        assert_eq!(bytes(1024 * 1024), "1.0 MB");
        assert_eq!(bytes(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(bytes(1024 * 1024 * 1024 * 1024), "1.00 TB");
    }
}

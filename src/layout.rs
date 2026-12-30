use pulldown_cmark::Alignment;
use std::io::{self, Write};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for part in s.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for g in part.graphemes(true) {
            let size = g.width();
            if used + size > width && used > 0 {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            line.push_str(g);
            used += size;
        }
        lines.push(line);
    }
    lines
}

pub fn table(
    out: &mut impl Write,
    rows: &[Vec<String>],
    align: &[Alignment],
    width: usize,
) -> io::Result<()> {
    let n = align.len();
    if n == 0 || rows.is_empty() {
        return Ok(());
    }
    if width < 6 * n + 1 {
        for row in rows.iter().skip(1) {
            writeln!(out, "{}", "─".repeat(width))?;
            for (key, val) in rows[0].iter().zip(row) {
                for line in wrap(&format!("{key}：{val}"), width) {
                    writeln!(out, "{line}")?
                }
            }
        }
        if rows.len() == 1 {
            for line in wrap(&rows[0].join(" │ "), width) {
                writeln!(out, "{line}")?
            }
        }
        return Ok(());
    }
    let available = width - 3 * n - 1;
    let mut sizes = vec![3; n];
    let mut want = vec![3; n];
    for row in rows {
        for (i, s) in row.iter().take(n).enumerate() {
            want[i] = want[i].max(s.lines().map(UnicodeWidthStr::width).max().unwrap_or(0));
        }
    }
    // Reserve enough space for short headings before expanding long cells.
    for target in 4..=12 {
        for (i, heading) in rows[0].iter().take(n).enumerate() {
            if heading.width() >= target && sizes.iter().sum::<usize>() < available {
                sizes[i] += 1;
            }
        }
    }
    for remaining in (1..=available - sizes.iter().sum::<usize>()).rev() {
        let best = (0..n)
            .filter(|&i| sizes[i] < want[i])
            .max_by_key(|&i| want[i] * 100 / sizes[i]);
        if let Some(i) = best {
            sizes[i] += 1
        } else {
            for (i, w) in sizes.iter_mut().enumerate() {
                *w += remaining / n + usize::from(i < remaining % n)
            }
            break;
        }
    }
    let rule = |l, m: &str, r| {
        format!(
            "{l}{}{r}",
            sizes
                .iter()
                .map(|w| "─".repeat(w + 2))
                .collect::<Vec<_>>()
                .join(m)
        )
    };
    writeln!(out, "{}", rule('┌', "┬", '┐'))?;
    for (j, row) in rows.iter().enumerate() {
        let cells: Vec<_> = sizes
            .iter()
            .enumerate()
            .map(|(i, &w)| wrap(row.get(i).map_or("", String::as_str), w))
            .collect();
        for k in 0..cells.iter().map(Vec::len).max().unwrap_or(1) {
            write!(out, "│")?;
            for (i, cell) in cells.iter().enumerate() {
                let s = cell.get(k).map_or("", String::as_str);
                let pad = sizes[i].saturating_sub(s.width());
                let left = match align[i] {
                    Alignment::Right => pad,
                    Alignment::Center => pad / 2,
                    _ => 0,
                };
                write!(out, " {}{s}{} │", " ".repeat(left), " ".repeat(pad - left))?;
            }
            writeln!(out)?;
        }
        if j + 1 < rows.len() && (j == 0 || cells.iter().any(|c| c.len() > 1)) {
            writeln!(out, "{}", rule('├', "┼", '┤'))?
        }
    }
    writeln!(out, "{}", rule('└', "┴", '┘'))
}

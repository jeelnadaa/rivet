//! Squarified treemap layout (Bruls, Huizing, van Wijk) for the storage analyzer.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

fn worst(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    let (mx, mn) = row.iter().fold((0.0f64, f64::MAX), |(a, b), &v| (a.max(v), b.min(v)));
    if sum <= 0.0 || mn <= 0.0 {
        return f64::MAX;
    }
    let s2 = side * side;
    (s2 * mx / (sum * sum)).max(sum * sum / (s2 * mn))
}

/// Lay out `sizes` (any order; zero sizes get empty cells) inside the rectangle, keeping each
/// cell's area proportional and its aspect ratio close to square. Returns cells in input order.
pub fn squarify(sizes: &[u64], x: f32, y: f32, w: f32, h: f32) -> Vec<Cell> {
    let mut out = vec![Cell { x, y, w: 0.0, h: 0.0 }; sizes.len()];
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    if total <= 0.0 || w <= 0.0 || h <= 0.0 {
        return out;
    }
    let mut order: Vec<usize> = (0..sizes.len()).filter(|&i| sizes[i] > 0).collect();
    order.sort_by(|a, b| sizes[*b].cmp(&sizes[*a]));
    let scale = (w as f64 * h as f64) / total;
    let areas: Vec<f64> = order.iter().map(|&i| sizes[i] as f64 * scale).collect();
    let (mut rx, mut ry, mut rw, mut rh) = (x as f64, y as f64, w as f64, h as f64);
    let mut i = 0;
    while i < areas.len() {
        let side = rw.min(rh);
        let mut row = vec![areas[i]];
        let mut j = i + 1;
        while j < areas.len() {
            let mut next = row.clone();
            next.push(areas[j]);
            if worst(&next, side) > worst(&row, side) {
                break;
            }
            row = next;
            j += 1;
        }
        let sum: f64 = row.iter().sum();
        if rw >= rh {
            // Column along the left edge.
            let cw = if rh > 0.0 { sum / rh } else { 0.0 };
            let mut cy = ry;
            for (k, a) in row.iter().enumerate() {
                let ch = if cw > 0.0 { a / cw } else { 0.0 };
                out[order[i + k]] = Cell { x: rx as f32, y: cy as f32, w: cw as f32, h: ch as f32 };
                cy += ch;
            }
            rx += cw;
            rw -= cw;
        } else {
            // Row along the top edge.
            let ch = if rw > 0.0 { sum / rw } else { 0.0 };
            let mut cx = rx;
            for (k, a) in row.iter().enumerate() {
                let cw = if ch > 0.0 { a / ch } else { 0.0 };
                out[order[i + k]] = Cell { x: cx as f32, y: ry as f32, w: cw as f32, h: ch as f32 };
                cx += cw;
            }
            ry += ch;
            rh -= ch;
        }
        i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_are_proportional_and_inside() {
        let sizes = [6u64, 6, 4, 3, 2, 2, 1, 0];
        let cells = squarify(&sizes, 0.0, 0.0, 600.0, 400.0);
        let total: f32 = sizes.iter().sum::<u64>() as f32;
        for (c, s) in cells.iter().zip(sizes) {
            let want = s as f32 / total * 600.0 * 400.0;
            assert!((c.w * c.h - want).abs() < 1.0, "{c:?} {want}");
            assert!(c.x >= -0.01 && c.y >= -0.01 && c.x + c.w <= 600.01 && c.y + c.h <= 400.01);
        }
        assert_eq!(cells[7].w * cells[7].h, 0.0);
        // Squarified: no cell is a sliver here.
        for c in cells.iter().take(7) {
            assert!(c.w.max(c.h) / c.w.min(c.h) < 4.0, "{c:?}");
        }
    }
}

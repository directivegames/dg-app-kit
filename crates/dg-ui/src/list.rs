//! How the theme list moves and breaks into columns, the same in GPUI and
//! egui.

use std::ops::Range;

/// Where a key moves the cursor in a list of `len` rows: Up and Down by
/// one row, Page Up and Page Down by `page` rows, Home and End to the ends.
/// It never wraps around. `None` for any other key, or an empty list.
pub fn step(key: &str, current: Option<usize>, len: usize, page: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let at = current.unwrap_or(0).min(last);
    let next = match key {
        "up" => at.saturating_sub(1),
        "down" if current.is_none() => 0,
        "down" => at + 1,
        "pageup" => at.saturating_sub(page),
        "pagedown" => at + page,
        "home" => 0,
        "end" => last,
        _ => return None,
    };
    Some(next.min(last))
}

/// Splits rows into columns of at most `per` rows. `headings` says which
/// rows are headings. A column never ends on a heading, and a section that
/// does not fit in what is left of a column starts the next one.
pub fn split(headings: &[bool], per: usize) -> Vec<Range<usize>> {
    let per = per.max(2);
    let len = headings.len();
    let mut columns = Vec::new();
    let mut start = 0;
    while start < len {
        let mut end = (start + per).min(len);
        if end < len && !headings[end] {
            // The last section to begin in this column is cut off: start it
            // in the next column instead, unless it is the column's first.
            if let Some(h) = (start + 1..end).rev().find(|ix| headings[*ix]) {
                end = h;
            }
        }
        if end < len && end - start > 1 && headings[end - 1] {
            end -= 1;
        }
        columns.push(start..end);
        start = end;
    }
    columns
}

/// Splits rows into columns of at most `per` rows, but no more than
/// `max_columns` of them: past that the columns grow taller instead.
pub fn fit(headings: &[bool], per: usize, max_columns: usize) -> Vec<Range<usize>> {
    let mut per = per.max(2);
    loop {
        let columns = split(headings, per);
        if columns.len() <= max_columns.max(1) || per >= headings.len() {
            return columns;
        }
        per += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{fit, split, step};

    /// Match the system, then Light with 8 themes, Dark with 18, and an
    /// app's section with 2.
    fn rows() -> Vec<bool> {
        let mut rows = vec![false];
        for count in [8, 18, 2] {
            rows.push(true);
            rows.extend(std::iter::repeat_n(false, count));
        }
        rows
    }

    #[test]
    fn rows_that_fit_stay_in_one_column() {
        assert_eq!(split(&rows(), 40), vec![0..32]);
    }

    #[test]
    fn a_section_that_does_not_fit_starts_the_next_column() {
        // Dark does not fit under Light, and the last section not under Dark.
        assert_eq!(split(&rows(), 20), vec![0..10, 10..29, 29..32]);
    }

    #[test]
    fn a_long_section_is_split_without_a_heading_at_a_column_end() {
        let rows = rows();
        for per in 2..rows.len() {
            let columns = split(&rows, per);
            assert_eq!(columns.first().map(|c| c.start), Some(0));
            assert_eq!(columns.last().map(|c| c.end), Some(rows.len()));
            for column in columns {
                assert!(column.len() <= per);
                assert!(column.len() == 1 || !rows[column.end - 1]);
            }
        }
    }

    #[test]
    fn columns_grow_taller_when_too_few_fit_across() {
        let columns = fit(&rows(), 4, 3);
        assert!(columns.len() <= 3);
        assert_eq!(columns.first().map(|c| c.start), Some(0));
        assert_eq!(columns.last().map(|c| c.end), Some(32));
    }

    #[test]
    fn keys_move_without_wrapping() {
        assert_eq!(step("down", Some(2), 3, 10), Some(2));
        assert_eq!(step("up", Some(0), 3, 10), Some(0));
        assert_eq!(step("down", None, 3, 10), Some(0));
        assert_eq!(step("end", Some(0), 3, 10), Some(2));
        assert_eq!(step("x", Some(0), 3, 10), None);
        assert_eq!(step("down", None, 0, 10), None);
    }
}

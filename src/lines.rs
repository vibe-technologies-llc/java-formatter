use std::{num::ParseIntError, str::FromStr};

use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineRange {
    start: usize,
    end: usize,
}

#[derive(Debug, PartialEq, Eq, Error)]
pub enum LineRangeError {
    #[error("expected START:END, such as 10:20")]
    MissingColon,
    #[error("`{text}` is not a line number: {source}")]
    NotANumber { text: String, source: ParseIntError },
    #[error("line numbers start at 1")]
    Zero,
    #[error("the range ends at line {end}, before it starts at line {start}")]
    Reversed { start: usize, end: usize },
}

impl LineRange {
    pub fn new(start: usize, end: usize) -> Result<Self, LineRangeError> {
        if start == 0 || end == 0 {
            return Err(LineRangeError::Zero);
        }

        if end < start {
            return Err(LineRangeError::Reversed { start, end });
        }
        Ok(Self { start, end })
    }

    pub fn from_hunk(start: usize, count: usize) -> Self {
        let first = start.max(1);

        if count == 0 {
            return Self {
                start: first,
                end: start + 1,
            };
        }
        Self {
            start: first,
            end: first + count - 1,
        }
    }
}

impl FromStr for LineRange {
    type Err = LineRangeError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (start, end) = text.split_once(':').ok_or(LineRangeError::MissingColon)?;
        let number = |part: &str| {
            part.trim()
                .parse::<usize>()
                .map_err(|source| LineRangeError::NotANumber {
                    text: part.to_owned(),
                    source,
                })
        };

        Self::new(number(start)?, number(end)?)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineSet {
    ranges: Vec<LineRange>,
}

impl LineSet {
    pub fn new(ranges: impl IntoIterator<Item = LineRange>) -> Self {
        let mut sorted: Vec<LineRange> = ranges.into_iter().collect();

        sorted.sort_unstable();

        let mut ranges: Vec<LineRange> = Vec::with_capacity(sorted.len());

        for range in sorted {
            match ranges.last_mut() {
                Some(last) if range.start <= last.end.saturating_add(1) => {
                    last.end = last.end.max(range.end);
                }

                _ => ranges.push(range),
            }
        }
        Self { ranges }
    }

    pub fn ranges(&self) -> &[LineRange] {
        &self.ranges
    }

    pub fn overlaps(&self, first: usize, last: usize) -> bool {
        let index = self.ranges.partition_point(|range| range.end < first);

        self.ranges
            .get(index)
            .is_some_and(|range| range.start <= last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: usize, end: usize) -> LineRange {
        LineRange::new(start, end).expect("a valid range")
    }

    #[test]
    fn ranges_parse_from_start_and_end() {
        assert_eq!("3:7".parse(), Ok(range(3, 7)));
        assert_eq!("5:5".parse(), Ok(range(5, 5)));

        assert_eq!("7".parse::<LineRange>(), Err(LineRangeError::MissingColon));
        assert_eq!("0:4".parse::<LineRange>(), Err(LineRangeError::Zero));
        assert_eq!(
            "9:4".parse::<LineRange>(),
            Err(LineRangeError::Reversed { start: 9, end: 4 })
        );
        assert!(matches!(
            "a:4".parse::<LineRange>(),
            Err(LineRangeError::NotANumber { .. })
        ));
        assert!(matches!(
            "-1:4".parse::<LineRange>(),
            Err(LineRangeError::NotANumber { .. })
        ));
    }

    #[test]
    fn sets_merge_touching_ranges() {
        let set = LineSet::new([range(10, 12), range(1, 2), range(3, 4), range(11, 20)]);

        assert_eq!(set.ranges(), &[range(1, 4), range(10, 20)]);
    }

    #[test]
    fn overlap_is_inclusive_on_both_ends() {
        let set = LineSet::new([range(5, 6), range(10, 10)]);

        assert!(set.overlaps(1, 5));
        assert!(set.overlaps(6, 9));
        assert!(set.overlaps(10, 10));
        assert!(set.overlaps(1, 100));

        assert!(!set.overlaps(1, 4));
        assert!(!set.overlaps(7, 9));
        assert!(!set.overlaps(11, 40));
        assert!(!LineSet::default().overlaps(1, 100));
    }

    #[test]
    fn hunks_become_ranges_and_deletions_touch_their_neighbours() {
        assert_eq!(LineRange::from_hunk(4, 3), range(4, 6));
        assert_eq!(LineRange::from_hunk(4, 1), range(4, 4));
        assert_eq!(LineRange::from_hunk(8, 0), range(8, 9));
        assert_eq!(LineRange::from_hunk(0, 0), range(1, 1));
    }
}

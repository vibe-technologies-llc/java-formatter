use std::cmp::Ordering;

#[derive(Debug, PartialEq, Eq)]
enum Part<'a> {
    Number(u64),
    Qualifier(&'a str),
}

fn parts(version: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = version.as_bytes();

    for index in 0..=bytes.len() {
        let boundary = index == bytes.len()
            || matches!(bytes[index], b'.' | b'-' | b'_' | b'+')
            || (index > start && bytes[index].is_ascii_digit() != bytes[start].is_ascii_digit());

        if !boundary {
            continue;
        }

        if index > start {
            let text = &version[start..index];

            out.push(text.parse().map_or(Part::Qualifier(text), Part::Number));
        }

        start = if index < bytes.len() && !bytes[index].is_ascii_alphanumeric() {
            index + 1
        } else {
            index
        };
    }
    out
}

fn qualifier_rank(text: &str) -> (u8, String) {
    let lower = text.to_ascii_lowercase();
    let rank = match lower.as_str() {
        "snapshot" => 0,
        "a" | "alpha" => 1,
        "b" | "beta" => 2,
        "m" | "milestone" => 3,
        "rc" | "cr" => 4,
        "ga" | "final" | "release" => 6,
        "sp" => 7,
        _ => 5,
    };
    (rank, lower)
}

pub fn compare(left: &str, right: &str) -> Ordering {
    let left = parts(left);
    let right = parts(right);

    for index in 0..left.len().max(right.len()) {
        let ordering = match (left.get(index), right.get(index)) {
            (Some(Part::Number(a)), Some(Part::Number(b))) => a.cmp(b),
            (Some(Part::Number(a)), None) => a.cmp(&0),
            (None, Some(Part::Number(b))) => 0.cmp(b),
            (Some(Part::Number(_)) | None, Some(Part::Qualifier(_))) => Ordering::Greater,
            (Some(Part::Qualifier(_)), Some(Part::Number(_)) | None) => Ordering::Less,

            (Some(Part::Qualifier(a)), Some(Part::Qualifier(b))) => {
                qualifier_rank(a).cmp(&qualifier_rank(b))
            }

            (None, None) => Ordering::Equal,
        };

        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    Ordering::Equal
}

pub fn is_exact(version: &str) -> bool {
    !version.is_empty()
        && !version.contains(['[', ']', '(', ')', ',', '$', '+', '*'])
        && !version.starts_with("latest")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_sort_above_their_prereleases_and_numbers_numerically() {
        let mut versions = vec![
            "2.0.0",
            "2.0.0-rc1",
            "10.0",
            "2.0.0-SNAPSHOT",
            "2.0.1",
            "1.9.9",
            "2.0.0-M2",
        ];

        versions.sort_by(|a, b| compare(a, b));

        assert_eq!(
            versions,
            vec![
                "1.9.9",
                "2.0.0-SNAPSHOT",
                "2.0.0-M2",
                "2.0.0-rc1",
                "2.0.0",
                "2.0.1",
                "10.0"
            ]
        );
    }

    #[test]
    fn trailing_zeros_do_not_matter() {
        assert_eq!(compare("2.0", "2.0.0"), Ordering::Equal);
        assert_eq!(compare("2.0.0-rc1", "2.0"), Ordering::Less);
    }

    #[test]
    fn ranges_and_placeholders_are_not_exact() {
        assert!(is_exact("5.10.2"));
        assert!(!is_exact("[1.0,2.0)"));
        assert!(!is_exact("${jackson.version}"));
        assert!(!is_exact("1.+"));
        assert!(!is_exact("latest.release"));
    }
}

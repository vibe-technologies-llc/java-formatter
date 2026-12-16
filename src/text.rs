use crate::config::LineEnding;

const BOM: char = '\u{feff}';

pub struct Decoded {
    pub body: String,
    bom: bool,
    crlf: bool,
}

impl Decoded {
    pub fn new(source: &str) -> Self {
        let (bom, rest) = source
            .strip_prefix(BOM)
            .map_or((false, source), |rest| (true, rest));
        let crlf = rest
            .find('\n')
            .is_some_and(|index| rest[..index].ends_with('\r'));

        Self {
            body: rest.replace("\r\n", "\n"),
            bom,
            crlf,
        }
    }

    pub fn encode(&self, formatted: &str, ending: LineEnding) -> String {
        let crlf = match ending {
            LineEnding::Auto => self.crlf,
            LineEnding::Lf => false,
            LineEnding::Crlf => true,
        };

        let mut out = String::with_capacity(formatted.len() + 8);

        if self.bom {
            out.push(BOM);
        }

        if crlf {
            out.push_str(&formatted.replace('\n', "\r\n"));
        } else {
            out.push_str(formatted);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_and_crlf_round_trip() {
        let decoded = Decoded::new("\u{feff}a\r\nb\r\n");

        assert_eq!(decoded.body, "a\nb\n");
        assert_eq!(
            decoded.encode(&decoded.body, LineEnding::Auto),
            "\u{feff}a\r\nb\r\n"
        );
        assert_eq!(
            decoded.encode(&decoded.body, LineEnding::Lf),
            "\u{feff}a\nb\n"
        );
    }
}

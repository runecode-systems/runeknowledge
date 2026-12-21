//! The legacy stylus format and the canonical painted Ink format.

mod painted;

pub(super) const OPEN: &str = concat!(
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 600\" fill=\"#182525\">\n",
    "<metadata id=\"runeknowledge-stylus-v1\">",
);
const MAX_STROKES: usize = 128;
const MAX_POINTS: usize = 1024;
const MAX_TOTAL_POINTS: usize = 8192;
pub(super) const MAX_BYTES: usize = 2 * 1024 * 1024;

pub(super) fn valid(source: &str) -> bool {
    source.len() <= MAX_BYTES
        && if source.starts_with(painted::OPEN) {
            painted::parse(source).is_some()
        } else {
            parse(source).is_some()
        }
}

fn parse(source: &str) -> Option<()> {
    let (metadata, paths) = source.strip_prefix(OPEN)?.split_once("</metadata>\n")?;
    let paths = paths.strip_suffix("</svg>\n")?;
    let mut metadata = Cursor(metadata);
    let mut paths = Cursor(paths);
    let mut strokes = 0;
    let mut total_points = 0;
    metadata.take("[")?;
    if metadata.take("]").is_none() {
        loop {
            strokes += 1;
            if strokes > MAX_STROKES {
                return None;
            }
            parse_stroke(&mut metadata, &mut paths, &mut total_points)?;
            if metadata.take("]").is_some() {
                break;
            }
            metadata.take(",")?;
        }
    }
    (metadata.0.is_empty() && paths.0.is_empty()).then_some(())
}

fn parse_stroke(
    metadata: &mut Cursor<'_>,
    paths: &mut Cursor<'_>,
    total: &mut usize,
) -> Option<()> {
    metadata.take("[")?;
    paths.take("<path d=\"")?;
    let mut previous = None;
    for _ in 0..MAX_POINTS {
        *total += 1;
        if *total > MAX_TOTAL_POINTS {
            return None;
        }
        metadata.take("[")?;
        let x = metadata.integer(0, 9600)?;
        metadata.take(",")?;
        let y = metadata.integer(0, 6000)?;
        metadata.take(",")?;
        metadata.integer(14, 74)?;
        metadata.take("]")?;

        // Each point has two arcs with fixed flags. Every distinct successive
        // position adds one four-corner strip. Geometry need not be regenerated.
        paths.take("M")?;
        paths.xy()?;
        for _ in 0..2 {
            paths.take("A")?;
            paths.fixed(700, 3700)?;
            paths.take(" ")?;
            paths.fixed(700, 3700)?;
            paths.take(" 0 0 1 ")?;
            paths.xy()?;
        }
        paths.take("Z")?;
        if previous.is_some_and(|point| point != (x, y)) {
            for command in ["M", "L", "L", "L"] {
                paths.take(command)?;
                paths.xy()?;
            }
            paths.take("Z")?;
        }
        previous = Some((x, y));

        if metadata.take("]").is_some() {
            return paths.take("\"/>\n");
        }
        metadata.take(",")?;
    }
    None
}

struct Cursor<'a>(&'a str);

impl Cursor<'_> {
    fn take(&mut self, token: &str) -> Option<()> {
        self.0 = self.0.strip_prefix(token)?;
        Some(())
    }

    fn digits(&mut self, max_digits: usize) -> Option<&str> {
        let len = self
            .0
            .bytes()
            .take(max_digits)
            .take_while(u8::is_ascii_digit)
            .count();
        if len == 0 {
            return None;
        }
        let (value, rest) = self.0.split_at(len);
        self.0 = rest;
        Some(value)
    }

    fn integer(&mut self, min: i32, max: i32) -> Option<i32> {
        let digits = self.digits(4)?;
        if digits.len() > 1 && digits.starts_with('0') {
            return None;
        }
        let value = digits.parse().ok()?;
        (min..=max).contains(&value).then_some(value)
    }

    fn fixed(&mut self, min: i32, max: i32) -> Option<()> {
        let negative = self.take("-").is_some();
        let whole = self.integer(0, 963)?;
        self.take(".")?;
        let digits = self.digits(3)?;
        if digits.len() != 3 {
            return None;
        }
        let value = whole * 1000 + digits.parse::<i32>().ok()?;
        let value = if negative { -value } else { value };
        (min..=max).contains(&value).then_some(())
    }

    fn xy(&mut self) -> Option<()> {
        self.fixed(-3700, 963_700)?;
        self.take(" ")?;
        self.fixed(-3700, 603_700)
    }
}

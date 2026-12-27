/// Reads a spoken percentage from normalized words, such as `100`, `fifty percent`, or `twenty five`.
pub fn parse(words: &[&str]) -> Option<u8> {
    let number: String = words
        .iter()
        .copied()
        .filter(|word| *word != "percent")
        .collect();
    let value = match number.as_str() {
        "hundred" | "ahundred" | "onehundred" => 100,
        digits if digits.starts_with(|c: char| c.is_ascii_digit()) => digits.parse().ok()?,
        spelled => spelled_below_hundred(spelled)?,
    };
    (value <= 100).then_some(value)
}

fn spelled_below_hundred(text: &str) -> Option<u8> {
    const SMALL: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let small = |text: &str| SMALL.iter().position(|word| *word == text);

    if let Some(value) = small(text) {
        return Some(value as u8);
    }
    let (index, unit) = TENS
        .iter()
        .enumerate()
        .find_map(|(index, ten)| Some((index, text.strip_prefix(ten)?)))?;
    let unit = match unit {
        "" => 0,
        unit => small(unit).filter(|value| (1..10).contains(value))?,
    };
    Some(((index + 2) * 10 + unit) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_digits_and_words() {
        assert_eq!(parse(&["100"]), Some(100));
        assert_eq!(parse(&["0", "percent"]), Some(0));
        assert_eq!(parse(&["fifty", "percent"]), Some(50));
        assert_eq!(parse(&["twenty", "five"]), Some(25));
        assert_eq!(parse(&["seventeen"]), Some(17));
        assert_eq!(parse(&["one", "hundred", "percent"]), Some(100));
    }

    #[test]
    fn rejects_everything_else() {
        for words in [
            &["150"][..],
            &["999"],
            &[],
            &["very"],
            &["twenty", "ten"],
            &["percent"],
        ] {
            assert_eq!(parse(words), None, "{words:?}");
        }
    }
}

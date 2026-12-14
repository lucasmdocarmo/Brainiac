/// Parse decimal digits with checked arithmetic and a caller-selected bound.
pub fn parse_bounded(input: &str, max: u64) -> Option<u64> {
    if input.is_empty() {
        return None;
    }
    let mut value = 0u64;
    for byte in input.bytes() {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u64::from(byte - b'0'))?;
        if value > max {
            return None;
        }
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::parse_bounded;
    #[test]
    fn boundaries() {
        assert_eq!(parse_bounded("18446744073709551615", u64::MAX), Some(u64::MAX));
        assert_eq!(parse_bounded("18446744073709551616", u64::MAX), None);
        assert_eq!(parse_bounded("000000000000000000000001", 1), Some(1));
        assert_eq!(parse_bounded("2", 1), None);
    }
    #[test]
    fn rejects_non_digits() {
        for value in ["", "+1", "-1", " 1", "1 ", "1a"] {
            assert_eq!(parse_bounded(value, u64::MAX), None);
        }
    }
}

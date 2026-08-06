/// Reproduce the reference implementation's MD5-hex to unsigned decimal MID.
#[must_use]
pub fn calculate(input: &str) -> String {
    let digest = md5::compute(input.as_bytes());
    u128::from_be_bytes(digest.0).to_string()
}

#[cfg(test)]
mod tests {
    use super::calculate;

    #[test]
    fn converts_full_md5_range_without_truncation() {
        assert_eq!(calculate(""), "281949768489412648962353822266799178366");
        assert_eq!(
            calculate("550e8400-e29b-41d4-a716-446655440000"),
            "308741372901437977228425563242293240765"
        );
    }
}

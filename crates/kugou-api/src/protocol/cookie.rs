use std::collections::BTreeMap;

const ATTRIBUTES: [&str; 7] = [
    "domain", "path", "expires", "max-age", "secure", "httponly", "samesite",
];

/// Parse cookie pairs while discarding `Set-Cookie` attributes.
#[must_use]
pub fn parse(input: &str) -> BTreeMap<String, String> {
    input
        .split(';')
        .filter_map(|part| {
            let part = part.trim();
            let (name, value) = part.split_once('=')?;
            let name = name.trim();
            if name.is_empty()
                || ATTRIBUTES
                    .iter()
                    .any(|attribute| name.eq_ignore_ascii_case(attribute))
            {
                return None;
            }
            Some((name.to_owned(), value.trim().to_owned()))
        })
        .collect()
}

pub fn merge(target: &mut BTreeMap<String, String>, input: &str) {
    target.extend(parse(input));
}

#[must_use]
pub fn format(cookies: &BTreeMap<String, String>) -> String {
    cookies
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::{format, parse};

    #[test]
    fn parses_equals_in_values_and_ignores_attributes() {
        let cookies = parse("token=a=b==; Domain=.kugou.com; Path=/; HttpOnly; userid=42");
        assert_eq!(cookies.get("token").unwrap(), "a=b==");
        assert_eq!(cookies.get("userid").unwrap(), "42");
        assert_eq!(format(&cookies), "token=a=b==; userid=42");
    }
}

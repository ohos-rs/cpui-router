//! Query string parsing and encoding, mirroring `URLSearchParams` and React Router's
//! `useSearchParams`.

use std::fmt;

/// The query string of a [`Location`](crate::Location), parsed into key-value pairs.
///
/// Pairs preserve their insertion order and allow duplicate keys, matching `URLSearchParams`
/// and `gpui-router`'s `SearchParams`.
///
/// # Examples
///
/// ```
/// use cpui_router::SearchParams;
///
/// let params = SearchParams::parse("?tag=rust&tag=cpui&page=2");
/// assert_eq!(params.get("tag"), Some("rust"));
/// assert_eq!(params.get_all("tag").collect::<Vec<_>>(), ["rust", "cpui"]);
/// assert_eq!(params.get("page"), Some("2"));
///
/// let updated = params.set("page", "3").delete("tag");
/// assert_eq!(updated.to_search(), "?page=3");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchParams {
    entries: Vec<(String, String)>,
}

impl SearchParams {
    /// Creates an empty set of search parameters.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a query string, with or without a leading `?`.
    #[must_use]
    pub fn parse(search: &str) -> Self {
        let search = search.strip_prefix('?').unwrap_or(search);
        if search.is_empty() {
            return Self::default();
        }

        let entries = search
            .split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| match pair.split_once('=') {
                Some((name, value)) => (percent_decode(name), percent_decode(value)),
                None => (percent_decode(pair), String::new()),
            })
            .collect();

        Self { entries }
    }

    /// Returns the first value associated with `name`, like `URLSearchParams.get`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Returns an iterator over every value associated with `name`, like `URLSearchParams.getAll`.
    pub fn get_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.entries
            .iter()
            .filter(move |(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Returns whether `name` is present in the query string, like `URLSearchParams.has`.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Returns whether there are no query parameters.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the number of key-value pairs, like `URLSearchParams.size`.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Iterates over every `(name, value)` pair in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// Replaces every value of `name` with `value`, like `URLSearchParams.set`.
    #[must_use]
    pub fn set(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name = name.into();
        let value = value.into();
        self.entries.retain(|(key, _)| key != &name);
        self.entries.push((name, value));
        self
    }

    /// Appends another `(name, value)` pair, like `URLSearchParams.append`.
    #[must_use]
    pub fn append(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.entries.push((name.into(), value.into()));
        self
    }

    /// Removes every entry matching `name`, like `URLSearchParams.delete`.
    #[must_use]
    pub fn delete(mut self, name: &str) -> Self {
        self.entries.retain(|(key, _)| key != name);
        self
    }

    /// Encodes the parameters as a query string with a leading `?`, or an empty string when empty.
    #[must_use]
    pub fn to_search(&self) -> String {
        if self.entries.is_empty() {
            return String::new();
        }

        let mut search = String::from("?");
        for (index, (name, value)) in self.entries.iter().enumerate() {
            if index > 0 {
                search.push('&');
            }
            search.push_str(&percent_encode(name));
            search.push('=');
            search.push_str(&percent_encode(value));
        }

        search
    }
}

impl fmt::Display for SearchParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_search())
    }
}

impl From<&str> for SearchParams {
    fn from(search: &str) -> Self {
        Self::parse(search)
    }
}

impl<K, V> FromIterator<(K, V)> for SearchParams
where
    K: Into<String>,
    V: Into<String>,
{
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let entries = iter.into_iter().map(|(k, v)| (k.into(), v.into())).collect();
        Self { entries }
    }
}

impl<K, V> Extend<(K, V)> for SearchParams
where
    K: Into<String>,
    V: Into<String>,
{
    fn extend<T: IntoIterator<Item = (K, V)>>(&mut self, iter: T) {
        self.entries.extend(iter.into_iter().map(|(k, v)| (k.into(), v.into())));
    }
}

/// Percent-encodes everything outside the RFC 3986 unreserved set.
pub(crate) fn percent_encode(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let bytes = value.as_bytes();
    let mut encoded = String::with_capacity(bytes.len());

    for &byte in bytes {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => {
                encoded.push('%');
                encoded.push(HEX[(byte >> 4) as usize] as char);
                encoded.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
    }

    encoded
}

/// Decodes `%XX` escape sequences. Invalid escapes are preserved verbatim so malformed strings
/// round-trip without panicking.
pub(crate) fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    if !bytes.contains(&b'%') {
        return value.to_owned();
    }

    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[index + 1..index + 3])
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            decoded.push(byte);
            index += 3;
            continue;
        }

        decoded.push(bytes[index]);
        index += 1;
    }

    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::SearchParams;

    #[test]
    fn parse_keeps_order_and_duplicates() {
        let params = SearchParams::parse("?tag=rust&tag=cpui&page=2");

        assert_eq!(params.len(), 3);
        assert_eq!(params.get("tag"), Some("rust"));
        assert_eq!(params.get_all("tag").collect::<Vec<_>>(), ["rust", "cpui"]);
        assert!(params.has("page"));
        assert!(!params.has("missing"));
        assert_eq!(
            params.iter().collect::<Vec<_>>(),
            [("tag", "rust"), ("tag", "cpui"), ("page", "2")]
        );
    }

    #[test]
    fn parse_handles_empty_and_valueless_pairs() {
        assert!(SearchParams::parse("").is_empty());
        assert!(SearchParams::parse("?").is_empty());

        let params = SearchParams::parse("?flag&next=1");
        assert_eq!(params.get("flag"), Some(""));
        assert_eq!(params.get("next"), Some("1"));
    }

    #[test]
    fn set_append_and_delete() {
        let params = SearchParams::parse("?tag=rust&tag=cpui")
            .set("tag", "router")
            .append("page", "2")
            .delete("missing");

        assert_eq!(params.get_all("tag").collect::<Vec<_>>(), ["router"]);
        assert_eq!(params.get("page"), Some("2"));
        assert_eq!(params.to_search(), "?tag=router&page=2");
    }

    #[test]
    fn encoding_round_trips() {
        let params = SearchParams::new()
            .append("q", "cpui router")
            .append("path", "src/lib.rs")
            .append("unicode", "中文")
            .append("ampersand", "a&b=c");

        let search = params.to_search();
        assert_eq!(
            search,
            "?q=cpui%20router&path=src%2Flib.rs&unicode=%E4%B8%AD%E6%96%87&ampersand=a%26b%3Dc"
        );
        assert_eq!(SearchParams::parse(&search), params);
    }

    #[test]
    fn invalid_escapes_are_preserved() {
        let params = SearchParams::parse("?q=%zz&ok=%41");
        assert_eq!(params.get("q"), Some("%zz"));
        assert_eq!(params.get("ok"), Some("A"));
    }
}

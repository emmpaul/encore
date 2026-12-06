//! Parsing of the request line the browser sends to the loopback redirect URI.

/// The path of the redirect URI registered with Spotify.
const CALLBACK_PATH: &str = "/callback";

/// What one request line received on the loopback address carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Callback {
    /// Spotify granted access: the authorization code to exchange.
    Code(String),
    /// Spotify redirected with an `error` parameter, for example `access_denied`.
    Error(String),
    /// The `state` parameter is missing or is not the one sent with the authorization URL.
    StateMismatch,
    /// Not a `GET` on the callback path, or a callback with neither code nor error.
    Unrelated,
}

/// Parses an HTTP request line such as `GET /callback?code=…&state=… HTTP/1.1`.
///
/// The `state` check comes first, so a forged request never yields a code or an error.
pub(crate) fn parse_callback(request_line: &str, expected_state: &str) -> Callback {
    let mut parts = request_line.split_ascii_whitespace();
    let (Some("GET"), Some(target)) = (parts.next(), parts.next()) else {
        return Callback::Unrelated;
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != CALLBACK_PATH {
        return Callback::Unrelated;
    }

    let mut code = None;
    let mut error = None;
    let mut state = None;
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "code" => code = Some(value.into_owned()),
            "error" => error = Some(value.into_owned()),
            "state" => state = Some(value.into_owned()),
            _ => {}
        }
    }

    if state.as_deref() != Some(expected_state) {
        return Callback::StateMismatch;
    }
    match (error, code) {
        (Some(error), _) => Callback::Error(error),
        (None, Some(code)) => Callback::Code(code),
        (None, None) => Callback::Unrelated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = "s7AtE";

    #[test]
    fn code_and_matching_state_give_the_code() {
        let parsed = parse_callback("GET /callback?code=AQB-c0de_1&state=s7AtE HTTP/1.1", STATE);
        assert_eq!(parsed, Callback::Code("AQB-c0de_1".to_owned()));
    }

    #[test]
    fn parameter_order_does_not_matter() {
        let parsed = parse_callback("GET /callback?state=s7AtE&code=abc HTTP/1.1", STATE);
        assert_eq!(parsed, Callback::Code("abc".to_owned()));
    }

    #[test]
    fn percent_encoded_values_are_decoded() {
        let parsed = parse_callback("GET /callback?code=a%2Bb&state=s7AtE HTTP/1.1", STATE);
        assert_eq!(parsed, Callback::Code("a+b".to_owned()));
    }

    #[test]
    fn error_parameter_is_reported() {
        let parsed = parse_callback(
            "GET /callback?error=access_denied&state=s7AtE HTTP/1.1",
            STATE,
        );
        assert_eq!(parsed, Callback::Error("access_denied".to_owned()));
    }

    #[test]
    fn mismatched_state_is_reported_even_with_a_code() {
        let parsed = parse_callback("GET /callback?code=abc&state=other HTTP/1.1", STATE);
        assert_eq!(parsed, Callback::StateMismatch);
    }

    #[test]
    fn missing_state_is_a_mismatch() {
        let parsed = parse_callback("GET /callback?code=abc HTTP/1.1", STATE);
        assert_eq!(parsed, Callback::StateMismatch);
    }

    #[test]
    fn mismatched_state_wins_over_an_error_parameter() {
        let parsed = parse_callback(
            "GET /callback?error=access_denied&state=other HTTP/1.1",
            STATE,
        );
        assert_eq!(parsed, Callback::StateMismatch);
    }

    #[test]
    fn unrelated_path_is_not_the_callback() {
        assert_eq!(
            parse_callback("GET /favicon.ico HTTP/1.1", STATE),
            Callback::Unrelated
        );
        assert_eq!(
            parse_callback("GET /callbackx?code=abc&state=s7AtE HTTP/1.1", STATE),
            Callback::Unrelated
        );
        assert_eq!(
            parse_callback("GET /other/callback?code=abc&state=s7AtE HTTP/1.1", STATE),
            Callback::Unrelated
        );
    }

    #[test]
    fn other_methods_and_malformed_lines_are_not_the_callback() {
        assert_eq!(
            parse_callback("POST /callback?code=abc&state=s7AtE HTTP/1.1", STATE),
            Callback::Unrelated
        );
        assert_eq!(parse_callback("", STATE), Callback::Unrelated);
        assert_eq!(parse_callback("garbage", STATE), Callback::Unrelated);
    }
}

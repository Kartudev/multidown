//! Traduce el texto de error de un motor.

use super::ProbeError;

pub fn classify(stderr: &str) -> ProbeError {
    let text = stderr.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
    if has(&["unsupported url", "no suitable extractor"]) {
        ProbeError::Unsupported
    } else if has(&["getaddrinfo", "failed to resolve", "name resolution", "network is unreachable", "nameresolutionerror"]) {
        ProbeError::Offline
    } else if has(&["login required", "sign in", "log in", "--cookies", "authorizationerror", "authrequired",
        "authenticationerror", "login page", "blocked by network security", "private", "nsfw tweet", "age-restricted"]) {
        ProbeError::NeedsLogin
    } else if has(&["unable to extract", "please report this issue", "outdated"]) {
        ProbeError::Outdated
    } else {
        let line = stderr
            .lines()
            .rev()
            .find(|l| l.to_ascii_lowercase().contains("error"))
            .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()))
            .unwrap_or("El motor no devolvió nada");
        ProbeError::Engine(line.trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clasifica() {
        for (text, expected) in [
            ("ERROR: [Instagram] x: login required", ProbeError::NeedsLogin),
            ("ERROR: Sign in to confirm you're not a bot", ProbeError::NeedsLogin),
            ("use --cookies-from-browser or --cookies", ProbeError::NeedsLogin),
            ("ERROR: Unsupported URL: https://a", ProbeError::Unsupported),
            ("[Errno 11001] getaddrinfo failed", ProbeError::Offline),
            ("Failed to resolve 'x.com'", ProbeError::Offline),
            ("AbortExtraction: \"You've been blocked by network security.\"", ProbeError::NeedsLogin),
            ("ERROR: Unable to extract title", ProbeError::Outdated),
        ] {
            assert_eq!(classify(text), expected, "{text}");
        }
    }

    #[test]
    fn otro_texto_se_conserva() {
        let e = classify("WARNING: ruido\nERROR: algo raro\n");
        assert_eq!(e, ProbeError::Engine("ERROR: algo raro".into()));
    }
}

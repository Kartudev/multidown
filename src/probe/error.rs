//! Traduce el texto de error de un motor.

use super::ProbeError;
use crate::i18n::t;

pub fn classify(stderr: &str) -> ProbeError {
    let text = stderr.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
    // Antes que nada: estos textos suelen mencionar también --cookies.
    if has(&["cookie database", "cookies database", "dpapi", "failed to decrypt"]) {
        ProbeError::Cookies
    } else if has(&["rate limit", "rate-limit", "http error 429"]) && !has(&["login required", "log in", "sign in"]) {
        ProbeError::RateLimited
    } else if has(&["unsupported url", "no suitable extractor", "no video could be found"]) {
        ProbeError::Unsupported
    } else if has(&["getaddrinfo", "failed to resolve", "name resolution", "network is unreachable", "nameresolutionerror"]) {
        ProbeError::Offline
    } else if has(&["login required", "sign in", "log in", "--cookies", "authorizationerror", "authrequired",
        "authenticationerror", "login page", "blocked by network security", "abortextraction: 'unavailable'", "private", "nsfw tweet", "age-restricted"]) {
        ProbeError::NeedsLogin
    } else if has(&["http error 403", "403: forbidden", "403 forbidden"]) {
        ProbeError::Blocked
    } else if has(&["unable to extract", "outdated"]) {
        ProbeError::Outdated
    } else {
        let line = stderr
            .lines()
            .rev()
            .find(|l| l.to_ascii_lowercase().contains("error"))
            .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()))
            .unwrap_or(t().no_output);
        let line = line.split("; please report").next().unwrap_or(line);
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
    fn fallos_reales_de_las_webs() {
        // Pedir que se informe del fallo no significa que falte actualizar.
        let vimeo = "ERROR: [vimeo] 1: Got HTTP Error 403 when using impersonate target; please report this issue on  https://x";
        assert_eq!(classify(vimeo), ProbeError::Blocked);
        let tumblr = "ERROR: [Tumblr] 1: Unable to download webpage: HTTP Error 403: Forbidden";
        assert_eq!(classify(tumblr), ProbeError::Blocked);
        let limit = "AbortExtraction: Aborting - Rate limit will reset at 00:31:16";
        assert_eq!(classify(limit), ProbeError::RateLimited);
        // Aunque el texto hable de --cookies, el problema es leerlas.
        for cookies in [
            "ERROR: Could not copy Chrome cookie database. See https://github.com/yt-dlp/yt-dlp/issues/7271",
            "ERROR: Failed to decrypt with DPAPI. See --cookies",
            "ERROR: could not find edge cookies database in 'C:/x'",
        ] {
            assert_eq!(classify(cookies), ProbeError::Cookies, "{cookies}");
        }
        assert_eq!(classify("AbortExtraction: 'Unavailable'"), ProbeError::NeedsLogin);
        assert_eq!(classify("ERROR: [twitter] 20: No video could be found in this tweet"), ProbeError::Unsupported);
    }

    #[test]
    fn otro_texto_se_conserva() {
        let e = classify("WARNING: ruido\nERROR: algo raro\n");
        assert_eq!(e, ProbeError::Engine("ERROR: algo raro".into()));
    }
}

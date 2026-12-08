//! Extrae y clasifica el enlace de un texto pegado.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    YouTube, X, Instagram, TikTok, Facebook, Reddit, Pinterest, Twitch, Vimeo,
    Dailymotion, SoundCloud, LinkedIn, Bluesky, Tumblr, Snapchat, Threads, Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    pub site: Site,
}

pub fn parse(text: &str) -> Option<Link> {
    text.split_whitespace().find_map(candidate)
}

fn candidate(word: &str) -> Option<Link> {
    let word = word.trim_matches(|c: char| "<>()[]\"'.,;!".contains(c));
    let (scheme, rest) = match word.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => {
            (s.to_ascii_lowercase(), r)
        }
        Some(_) => return None,
        None => ("https".to_owned(), word),
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, tail) = rest.split_at(end);
    let host = host.to_ascii_lowercase();
    if host.contains('@') {
        return None;
    }
    let name = host.split(':').next().unwrap_or("");
    let valid = name.split('.').count() >= 2
        && name.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-'))
        && name.rsplit('.').next().is_some_and(|t| t.len() >= 2 && t.chars().all(char::is_alphabetic));
    if !valid {
        return None;
    }
    let site = site_of(name);
    // Sin esquema solo se acepta una web conocida o algo con ruta.
    if !word.contains("://") && site == Site::Other && !tail.starts_with('/') {
        return None;
    }
    Some(Link { url: format!("{scheme}://{host}{}", clean(tail, site)), site })
}

fn site_of(host: &str) -> Site {
    const DOMAINS: &[(&str, Site)] = &[
        ("youtube.com", Site::YouTube), ("youtu.be", Site::YouTube),
        ("x.com", Site::X), ("twitter.com", Site::X),
        ("instagram.com", Site::Instagram),
        ("tiktok.com", Site::TikTok),
        ("facebook.com", Site::Facebook), ("fb.watch", Site::Facebook),
        ("reddit.com", Site::Reddit), ("redd.it", Site::Reddit),
        ("pinterest.com", Site::Pinterest), ("pinterest.es", Site::Pinterest), ("pin.it", Site::Pinterest),
        ("twitch.tv", Site::Twitch),
        ("vimeo.com", Site::Vimeo),
        ("dailymotion.com", Site::Dailymotion), ("dai.ly", Site::Dailymotion),
        ("soundcloud.com", Site::SoundCloud),
        ("linkedin.com", Site::LinkedIn),
        ("bsky.app", Site::Bluesky),
        ("tumblr.com", Site::Tumblr),
        ("snapchat.com", Site::Snapchat),
        ("threads.net", Site::Threads), ("threads.com", Site::Threads),
    ];
    DOMAINS
        .iter()
        .find(|(d, _)| host == *d || host.strip_suffix(d).is_some_and(|p| p.ends_with('.')))
        .map_or(Site::Other, |(_, s)| *s)
}

/// Quita los parámetros de rastreo.
fn clean(tail: &str, site: Site) -> String {
    let (tail, fragment) = match tail.split_once('#') {
        Some((t, f)) => (t, Some(f)),
        None => (tail, None),
    };
    let Some((path, query)) = tail.split_once('?') else {
        return match fragment {
            Some(f) => format!("{tail}#{f}"),
            None => tail.to_owned(),
        };
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|p| {
            let key = p.split('=').next().unwrap_or("");
            !(key.is_empty()
                || key.starts_with("utm_")
                || matches!(key, "si" | "igsh" | "igshid" | "fbclid")
                || (site == Site::X && matches!(key, "s" | "t")))
        })
        .collect();
    let mut out = path.to_owned();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrae_de_texto_compartido() {
        let l = parse("mira esto https://vm.tiktok.com/ZM123/ jaja").unwrap();
        assert_eq!((l.url.as_str(), l.site), ("https://vm.tiktok.com/ZM123/", Site::TikTok));
    }

    #[test]
    fn sin_esquema() {
        assert_eq!(parse("youtu.be/abc").unwrap().url, "https://youtu.be/abc");
    }

    #[test]
    fn quita_rastreo_y_conserva_v() {
        let l = parse("https://www.youtube.com/watch?v=abc&si=zz&utm_source=x").unwrap();
        assert_eq!(l.url, "https://www.youtube.com/watch?v=abc");
    }

    #[test]
    fn dominios() {
        for (u, s) in [
            ("https://x.com/a/status/1", Site::X),
            ("https://twitter.com/a/status/1", Site::X),
            ("https://pin.it/a", Site::Pinterest),
            ("https://es.pinterest.com/pin/1/", Site::Pinterest),
            ("https://v.redd.it/a", Site::Reddit),
            ("https://fb.watch/a", Site::Facebook),
            ("https://bsky.app/profile/a/post/b", Site::Bluesky),
            ("https://threads.net/@a/post/b", Site::Threads),
            ("https://notx.com/a", Site::Other),
            ("https://x.com.evil.example/a", Site::Other),
        ] {
            assert_eq!(parse(u).unwrap().site, s, "{u}");
        }
    }

    #[test]
    fn no_es_enlace() {
        assert!(parse("hola mundo").is_none());
        assert!(parse("file:///c:/x").is_none());
        assert!(parse("version 1.5 ya").is_none());
        assert!(parse("alguien@correo.com").is_none());
    }
}

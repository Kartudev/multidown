//! Interpreta la salida de `gallery-dl -j`.

use serde_json::Value;

use crate::i18n::{fill, t};

use super::{Content, Item, ItemKind, Media, ProbeError, error};

const FILE: i64 = 3;
const FAILURE: i64 = -1;

fn messages(json: &str) -> Result<Vec<Value>, ProbeError> {
    serde_json::from_str(json)
        .map_err(|e| ProbeError::Engine(format!("{}: {e}", fill(t().unreadable, "gallery-dl"))))
}

pub fn parse(json: &str) -> Result<Media, ProbeError> {
    let messages = messages(json)?;
    let mut items = Vec::new();
    let mut title = None;
    let mut author = None;
    let mut failure = None;
    for message in &messages {
        let kind = message[0].as_i64();
        if kind == Some(FAILURE) {
            let detail = format!(
                "{}: {}",
                message[1]["error"].as_str().unwrap_or("error"),
                message[1]["message"].as_str().unwrap_or("")
            );
            failure = Some(error::classify(&detail));
            continue;
        }
        let meta = message.as_array().and_then(|m| m.last()).unwrap_or(&Value::Null);
        title = title.or_else(|| first_text(meta, &["/title", "/grid_title", "/content", "/description", "/text"]));
        author = author.or_else(|| {
            first_text(meta, &["/author/name", "/author/nick", "/author/handle", "/username", "/pinner/username", "/user/name", "/owner", "/author"])
        });
        if kind != Some(FILE) {
            continue;
        }
        let Some(url) = message[1].as_str() else { continue };
        let kind = kind_of(url, meta);
        let preview = match kind {
            ItemKind::Image => Some(url.to_owned()),
            _ => first_text_full(meta, &["/thumbnail", "/display_url", "/preview"]),
        }
        .filter(|u| u.starts_with("http"));
        items.push(Item { index: items.len() + 1, kind, preview });
    }
    if items.is_empty() {
        return Err(failure.unwrap_or(ProbeError::Unsupported));
    }
    Ok(Media {
        title: title.unwrap_or_else(|| t().post.to_owned()),
        author,
        duration: None,
        thumbnail: items[0].preview.clone(),
        content: Content::Gallery(items),
    })
}

fn first_text_full(meta: &Value, pointers: &[&str]) -> Option<String> {
    pointers
        .iter()
        .find_map(|p| meta.pointer(p)?.as_str().filter(|s| !s.is_empty()))
        .map(str::to_owned)
}

/// Una sola línea y de longitud razonable para la ficha.
fn first_text(meta: &Value, pointers: &[&str]) -> Option<String> {
    let text = first_text_full(meta, pointers)?;
    Some(text.lines().next().unwrap_or("").chars().take(120).collect())
}

fn kind_of(url: &str, meta: &Value) -> ItemKind {
    let extension = meta["extension"].as_str().map(str::to_ascii_lowercase).unwrap_or_else(|| {
        let path = url.split(['?', '#']).next().unwrap_or("");
        path.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
    });
    if meta["type"] == "animated_gif" || extension == "gif" {
        ItemKind::Gif
    } else if matches!(extension.as_str(), "mp4" | "webm" | "mov" | "m4v" | "mkv")
        || url.starts_with("ytdl:")
    {
        ItemKind::Video
    } else {
        ItemKind::Image
    }
}

/// Cierto si algún archivo debe bajarse con yt-dlp (`ytdl:` en la URL).
pub fn needs_ytdlp(json: &str) -> bool {
    messages(json).is_ok_and(|m| {
        m.iter()
            .any(|m| m[0].as_i64() == Some(FILE) && m[1].as_str().is_some_and(|u| u.starts_with("ytdl:")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::{Content, Item, ItemKind};

    fn items(m: Media) -> Vec<Item> {
        match m.content {
            Content::Gallery(i) => i,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn tres_fotos_numeradas() {
        let j = r#"[[2,{"title":"Hola","author":{"name":"ana"}}],
          [3,"https://i/1.jpg",{"extension":"jpg"}],
          [3,"https://i/2.jpg",{"extension":"jpg"}],
          [3,"https://i/3.png",{"extension":"png"}]]"#;
        let m = parse(j).unwrap();
        assert_eq!((m.title.as_str(), m.author.as_deref()), ("Hola", Some("ana")));
        assert_eq!(m.thumbnail.as_deref(), Some("https://i/1.jpg"));
        let it = items(m);
        assert_eq!(it.iter().map(|i| i.index).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(it.iter().all(|i| i.kind == ItemKind::Image));
    }

    #[test]
    fn tipo_por_extension_y_gif_de_x() {
        let j = r#"[[3,"https://v/a.mp4",{"extension":"mp4"}],
                    [3,"https://v/b.mp4",{"extension":"mp4","type":"animated_gif"}]]"#;
        let it = items(parse(j).unwrap());
        assert_eq!((it[0].kind, it[1].kind), (ItemKind::Video, ItemKind::Gif));
        assert_eq!(it[0].preview, None);
    }

    #[test]
    fn alternativas_de_la_misma_foto_no_cuentan() {
        // El tipo 3 es un archivo; el 6 es una cola de otra página.
        let j = r#"[[3,"https://i/1.jpg",{"extension":"jpg"}],[6,"https://otra",{}]]"#;
        assert_eq!(items(parse(j).unwrap()).len(), 1);
    }

    #[test]
    fn sin_archivos_es_unsupported() {
        assert_eq!(parse("[]"), Err(ProbeError::Unsupported));
    }

    #[test]
    fn error_de_login() {
        let j = r#"[[-1,{"error":"AuthorizationError","message":"Login required"}]]"#;
        assert_eq!(parse(j), Err(ProbeError::NeedsLogin));
    }

    #[test]
    fn respuesta_real_de_pinterest() {
        let m = parse(include_str!("../../tests/fixtures/pinterest.json")).unwrap();
        assert_eq!((m.title.as_str(), m.author.as_deref()), ("Next stop: Pinterest!", Some("alguien")));
        assert_eq!(items(m).len(), 1);
    }

    #[test]
    fn detecta_ytdl() {
        assert!(needs_ytdlp(r#"[[3,"ytdl:https://v.redd.it/a",{}]]"#));
        assert!(!needs_ytdlp(r#"[[3,"https://i/1.jpg",{}]]"#));
    }
}

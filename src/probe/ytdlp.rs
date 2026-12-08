//! Interpreta la salida de `yt-dlp -J`.

use serde_json::Value;

use crate::i18n::{fill, t};

use super::{AudioEntry, AudioOption, Content, Media, ProbeError, VideoOption};

pub fn parse(json: &str) -> Result<Media, ProbeError> {
    let root: Value = serde_json::from_str(json)
        .map_err(|e| ProbeError::Engine(format!("{}: {e}", fill(t().unreadable, "yt-dlp"))))?;
    if root["_type"] == "playlist" {
        return Err(ProbeError::Playlist);
    }
    let duration = root["duration"].as_f64();
    let formats: Vec<&Value> = match root["formats"].as_array() {
        Some(list) => list.iter().collect(),
        None if root["url"].is_string() => vec![&root],
        None => return Err(ProbeError::Unsupported),
    };

    let size = |f: &Value| -> Option<u64> {
        f["filesize"]
            .as_u64()
            .or_else(|| f["filesize_approx"].as_u64())
            .or_else(|| Some((f["tbr"].as_f64().or_else(|| f["abr"].as_f64())? * 125.0 * duration?) as u64))
    };
    let codec = |f: &Value, key: &str| f[key].as_str().map(str::to_ascii_lowercase);
    // Los guiones gráficos (storyboards) no llevan ni vídeo ni audio.
    let is_audio_only = |f: &Value| {
        codec(f, "vcodec").as_deref() == Some("none") && codec(f, "acodec").as_deref() != Some("none")
    };
    let is_video = |f: &Value| codec(f, "vcodec").as_deref() != Some("none") && f["ext"] != "mhtml";

    let best_audio = formats
        .iter()
        .filter(|f| is_audio_only(f))
        .max_by(|a, b| {
            let rank = |f: &Value| (f["ext"] == "m4a", f["abr"].as_f64().unwrap_or(0.0));
            rank(a).partial_cmp(&rank(b)).unwrap_or(std::cmp::Ordering::Equal)
        })
        .and_then(|f| size(f));

    // Una opción por altura; dentro de cada una manda h264, como al descargar.
    let mut by_height = std::collections::BTreeMap::<u32, (bool, u64, &Value)>::new();
    for f in formats.iter().filter(|f| is_video(f)) {
        let height = f["height"].as_u64().unwrap_or(0) as u32;
        let h264 = codec(f, "vcodec").is_some_and(|c| c.starts_with("avc") || c.starts_with("h264"));
        let rank = (h264, size(f).unwrap_or(0), *f);
        match by_height.get(&height) {
            Some(old) if (old.0, old.1) >= (rank.0, rank.1) => {}
            _ => {
                by_height.insert(height, rank);
            }
        }
    }
    if by_height.len() > 1 {
        by_height.remove(&0);
    }
    let video: Vec<VideoOption> = by_height
        .into_iter()
        .rev()
        .map(|(height, (_, _, f))| {
            let short = f["width"].as_u64().map_or(height, |w| height.min(w as u32));
            let label = if short == 0 { "Original".to_owned() } else { format!("{short}p") };
            let silent = codec(f, "acodec").as_deref() == Some("none");
            let bytes = size(f).map(|b| b + if silent { best_audio.unwrap_or(0) } else { 0 });
            VideoOption { height, label, bytes }
        })
        .collect();

    let has_sound = formats.iter().any(|f| codec(f, "acodec").as_deref() != Some("none"));
    let mp3 = |kbps: u32| AudioEntry {
        kind: AudioOption::Mp3(kbps),
        bytes: duration.map(|d| (f64::from(kbps) * 125.0 * d) as u64),
    };
    let audio = if has_sound {
        vec![mp3(320), mp3(192), AudioEntry { kind: AudioOption::M4a, bytes: best_audio }]
    } else {
        Vec::new()
    };
    if video.is_empty() && audio.is_empty() {
        return Err(ProbeError::Unsupported);
    }

    let text = |key: &str| root[key].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    Ok(Media {
        title: text("title").unwrap_or_else(|| t().untitled.to_owned()),
        author: text("uploader").or_else(|| text("channel")),
        duration: duration.map(|d| d.round() as u32),
        thumbnail: text("thumbnail"),
        content: Content::Video { video, audio },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::{AudioOption, Content, VideoOption};

    const JSON: &str = r#"{
      "title": "Un vídeo", "uploader": "Alguien", "duration": 100, "thumbnail": "https://i/t.jpg",
      "formats": [
        {"format_id":"sb","vcodec":"none","acodec":"none","height":90},
        {"format_id":"a","vcodec":"none","acodec":"mp4a.40.2","filesize":1000000,"abr":128},
        {"format_id":"7","vcodec":"avc1","acodec":"none","width":1280,"height":720,"filesize":3000000},
        {"format_id":"9","vcodec":"vp9","acodec":"none","width":1920,"height":1080,"filesize":4000000},
        {"format_id":"1","vcodec":"avc1","acodec":"none","width":1920,"height":1080,"filesize":5000000}
      ]}"#;

    fn video(m: &Media) -> &[VideoOption] {
        match &m.content {
            Content::Video { video, .. } => video,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn una_opcion_por_altura_de_mayor_a_menor() {
        let m = parse(JSON).unwrap();
        assert_eq!(video(&m).iter().map(|v| v.height).collect::<Vec<_>>(), [1080, 720]);
        assert_eq!((m.title.as_str(), m.author.as_deref(), m.duration), ("Un vídeo", Some("Alguien"), Some(100)));
    }

    #[test]
    fn suma_audio_al_tamano() {
        // De las dos de 1080 manda la h264, que es la que se descargará.
        assert_eq!(video(&parse(JSON).unwrap())[0].bytes, Some(6_000_000));
    }

    #[test]
    fn estima_con_tbr_si_no_hay_tamano() {
        let j = r#"{"title":"t","duration":10,"formats":[{"vcodec":"avc1","acodec":"mp4a","height":360,"width":640,"tbr":800}]}"#;
        assert_eq!(video(&parse(j).unwrap())[0].bytes, Some(1_000_000));
    }

    #[test]
    fn vertical_se_etiqueta_por_el_lado_corto() {
        let j = r#"{"title":"t","formats":[{"vcodec":"h264","height":1920,"width":1080}]}"#;
        let m = parse(j).unwrap();
        assert_eq!((video(&m)[0].label.as_str(), video(&m)[0].height), ("1080p", 1920));
    }

    #[test]
    fn audio_ofrece_mp3_320_192_y_m4a() {
        let Content::Video { audio, .. } = parse(JSON).unwrap().content else { panic!() };
        assert_eq!(audio.iter().map(|a| a.kind).collect::<Vec<_>>(),
            [AudioOption::Mp3(320), AudioOption::Mp3(192), AudioOption::M4a]);
        assert_eq!(audio[0].bytes, Some(4_000_000));
        assert_eq!(audio[2].bytes, Some(1_000_000));
    }

    #[test]
    fn video_directo_sin_formatos() {
        let j = r#"{"title":"t","url":"https://v/a.mp4","ext":"mp4","vcodec":"h264","height":720,"width":1280}"#;
        assert_eq!(video(&parse(j).unwrap())[0].height, 720);
    }

    #[test]
    fn solo_audio_no_ofrece_video() {
        let j = r#"{"title":"t","duration":10,"formats":[{"vcodec":"none","acodec":"opus","abr":64}]}"#;
        let Content::Video { video, audio } = parse(j).unwrap().content else { panic!() };
        assert!(video.is_empty());
        assert_eq!(audio.len(), 3);
    }

    #[test]
    fn respuesta_real_de_youtube() {
        let m = parse(include_str!("../../tests/fixtures/youtube.json")).unwrap();
        let labels: Vec<&str> = video(&m).iter().map(|v| v.label.as_str()).collect();
        assert_eq!(&labels[..3], ["2160p", "1440p", "1080p"]);
        assert!(video(&m).iter().all(|v| v.bytes.is_some_and(|b| b > 1_000_000)));
    }

    #[test]
    fn lista_da_error_playlist() {
        assert_eq!(parse(r#"{"_type":"playlist","title":"x","entries":[]}"#), Err(ProbeError::Playlist));
    }
}

//! Descarga, verificación e instalación desde las publicaciones oficiales.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use super::{Engine, Engines};
use crate::i18n::{fill, t};

const DAY: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Un solo ejecutable.
    Raw,
    Zip,
    TarXz,
}

struct Source {
    release: &'static str,
    asset: &'static str,
    sums: &'static str,
    kind: Kind,
}

fn source(engine: Engine) -> Source {
    let windows = cfg!(windows);
    match engine {
        Engine::YtDlp => Source {
            release: "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest",
            asset: if windows { "yt-dlp_win.zip" } else { "yt-dlp_linux.zip" },
            sums: "SHA2-256SUMS",
            kind: Kind::Zip,
        },
        Engine::GalleryDl => Source {
            release: "https://codeberg.org/api/v1/repos/mikf/gallery-dl/releases/latest",
            asset: if windows { "gallery-dl.exe" } else { "gallery-dl.bin" },
            sums: "SHA256SUMS",
            kind: Kind::Raw,
        },
        Engine::Ffmpeg => Source {
            release: "https://api.github.com/repos/yt-dlp/FFmpeg-Builds/releases/latest",
            asset: if windows { "ffmpeg-master-latest-win64-gpl.zip" } else { "ffmpeg-master-latest-linux64-gpl.tar.xz" },
            sums: "checksums.sha256",
            kind: if windows { Kind::Zip } else { Kind::TarXz },
        },
        Engine::Deno => Source {
            release: "https://api.github.com/repos/denoland/deno/releases/latest",
            asset: if windows { "deno-x86_64-pc-windows-msvc.zip" } else { "deno-x86_64-unknown-linux-gnu.zip" },
            sums: if windows { "deno-x86_64-pc-windows-msvc.zip.sha256sum" } else { "deno-x86_64-unknown-linux-gnu.zip.sha256sum" },
            kind: Kind::Zip,
        },
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent("multidown")
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build()
}

struct Release {
    version: String,
    asset_url: String,
    sums_url: String,
}

fn fetch_text(url: &str) -> Result<String, String> {
    let response = agent().get(url).call().map_err(|e| e.to_string())?;
    response.into_string().map_err(|e| e.to_string())
}

fn latest(engine: Engine) -> Result<Release, String> {
    let source = source(engine);
    let text = fetch_text(source.release)
        .map_err(|e| format!("{}: {e}", fill(t().query_failed, engine.name())))?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let url = |name: &str| {
        json["assets"]
            .as_array()
            .and_then(|a| a.iter().find(|a| a["name"] == name))
            .and_then(|a| a["browser_download_url"].as_str())
            .filter(|u| u.starts_with("https://"))
            .map(str::to_owned)
            .ok_or_else(|| format!("{}: {name}", fill(t().release_without, engine.name())))
    };
    let version: String = json["tag_name"]
        .as_str()
        .unwrap_or("0")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    Ok(Release { version, asset_url: url(source.asset)?, sums_url: url(source.sums)? })
}

pub fn install(engines: &Engines, engine: Engine, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    let _one = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
    let release = latest(engine)?;
    install_release(engines, engine, &release, progress)
}

/// Una instalación cada vez: la manual y la diaria comparten carpetas.
static INSTALLING: Mutex<()> = Mutex::new(());

fn install_release(
    engines: &Engines,
    engine: Engine,
    release: &Release,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    let fail = |e: String| format!("{}: {e}", fill(t().download_failed, engine.name()));
    let sums = fetch_text(&release.sums_url).map_err(fail)?;
    let expected = find_sum(&sums, source(engine).asset)
        .ok_or_else(|| fail(t().no_checksum.into()))?;

    fs::create_dir_all(engines.root()).map_err(|e| fail(e.to_string()))?;
    let temp = engines.root().join(format!("{}-{}.download", engine.name(), std::process::id()));
    let result = (|| {
        let response = agent().get(&release.asset_url).call().map_err(|e| fail(e.to_string()))?;
        let total = response.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
        let mut reader = response.into_reader();
        let mut file = File::create(&temp).map_err(|e| fail(e.to_string()))?;
        let mut buffer = vec![0; 128 * 1024];
        let mut done = 0;
        loop {
            let n = reader.read(&mut buffer).map_err(|e| fail(e.to_string()))?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n]).map_err(|e| fail(e.to_string()))?;
            done += n as u64;
            progress(done, total);
        }
        drop(file);
        place(engines, engine, &temp, &expected, &release.version)
    })();
    let _ = fs::remove_file(&temp);
    result
}

/// Actualiza yt-dlp y gallery-dl si hay versión nueva. Como mucho una vez al día.
pub fn update_if_stale(engines: &Engines, now: SystemTime) -> Result<(), String> {
    if !is_stale(engines, now) {
        return Ok(());
    }
    update(engines)?;
    mark_checked(engines, now);
    Ok(())
}

pub fn update(engines: &Engines) -> Result<(), String> {
    // La versión se mira con el cerrojo puesto: quien llega segundo ya la ve.
    let _one = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
    for engine in [Engine::YtDlp, Engine::GalleryDl] {
        let release = latest(engine)?;
        if engines.version(engine).as_deref() != Some(release.version.as_str()) {
            install_release(engines, engine, &release, &mut |_, _| {})?;
        }
    }
    Ok(())
}

/// Instala un archivo ya descargado, solo si su suma coincide.
pub fn place(engines: &Engines, engine: Engine, file: &Path, sha256: &str, version: &str) -> Result<(), String> {
    static PLACING: Mutex<()> = Mutex::new(());
    let _one = PLACING.lock().unwrap_or_else(|e| e.into_inner());
    let io = |e: std::io::Error| format!("{}: {e}", fill(t().install_failed, engine.name()));
    let mut hasher = Sha256::new();
    std::io::copy(&mut File::open(file).map_err(io)?, &mut hasher).map_err(io)?;
    if !format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(sha256) {
        return Err(fill(t().check_failed, engine.name()));
    }

    let home = engines.root().join(engine.name());
    let partial = home.join(format!("{version}.partial"));
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(&partial).map_err(io)?;
    let extracted = match source(engine).kind {
        Kind::Zip => extract(engine, file, &partial),
        Kind::TarXz => extract_tar_xz(engine, file, &partial),
        Kind::Raw => fs::copy(file, partial.join(engine.exe())).map(drop).map_err(io),
    }
    .and_then(|()| make_executable(&partial));
    if let Err(e) = extracted.and_then(|()| {
        if partial.join(engine.exe()).is_file() {
            Ok(())
        } else {
            Err(format!("{}: {}", fill(t().package_without, engine.name()), engine.exe()))
        }
    }) {
        let _ = fs::remove_dir_all(&partial);
        return Err(e);
    }

    // Nunca se escribe encima de una versión que pueda estar en uso.
    let name = (1..)
        .map(|n| if n == 1 { version.to_owned() } else { format!("{version}-{n}") })
        .find(|n| !home.join(n).exists() || fs::remove_dir_all(home.join(n)).is_ok())
        .expect("siempre hay un nombre libre");
    let previous = engines.version(engine);
    fs::rename(&partial, home.join(&name)).map_err(io)?;
    let pointer = home.join("current.new");
    fs::write(&pointer, &name).map_err(io)?;
    fs::rename(&pointer, home.join("current")).map_err(io)?;
    for entry in fs::read_dir(&home).into_iter().flatten().flatten() {
        // La anterior se queda: puede haber una descarga usándola.
        let keep = |v: &str| v == name || previous.as_deref() == Some(v);
        if entry.path().is_dir() && !keep(&entry.file_name().to_string_lossy()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

fn extract(engine: Engine, file: &Path, into: &Path) -> Result<(), String> {
    let bad = |e: &dyn std::fmt::Display| format!("{}: {e}", fill(t().package_broken, engine.name()));
    let mut zip = zip::ZipArchive::new(File::open(file).map_err(|e| bad(&e))?).map_err(|e| bad(&e))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| bad(&e))?;
        let Some(name) = entry.enclosed_name() else {
            return Err(bad(&"zip path traversal"));
        };
        if entry.is_dir() {
            continue;
        }
        let target: PathBuf = if engine == Engine::Ffmpeg {
            match name.file_name() {
                Some(f) if is_ffmpeg_tool(f) => into.join(f),
                _ => continue,
            }
        } else {
            into.join(name)
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| bad(&e))?;
        }
        std::io::copy(&mut entry, &mut File::create(&target).map_err(|e| bad(&e))?).map_err(|e| bad(&e))?;
    }
    Ok(())
}

fn is_ffmpeg_tool(name: &std::ffi::OsStr) -> bool {
    ["ffmpeg", "ffprobe"].iter().any(|n| name == format!("{n}{}", std::env::consts::EXE_SUFFIX).as_str())
}

/// Los de ffmpeg vienen en `.tar.xz`: se descomprime a un archivo y se leen sus ejecutables.
#[cfg(unix)]
fn extract_tar_xz(engine: Engine, file: &Path, into: &Path) -> Result<(), String> {
    let bad = |e: &dyn std::fmt::Display| format!("{}: {e}", fill(t().package_broken, engine.name()));
    let tar_file = into.join("paquete.tar");
    let mut input = std::io::BufReader::new(File::open(file).map_err(|e| bad(&e))?);
    let mut output = File::create(&tar_file).map_err(|e| bad(&e))?;
    lzma_rs::xz_decompress(&mut input, &mut output).map_err(|e| bad(&e))?;
    drop(output);
    let result = (|| {
        let mut archive = tar::Archive::new(File::open(&tar_file)?);
        for entry in archive.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.into_owned();
            match path.file_name() {
                Some(f) if entry.header().entry_type().is_file() && is_ffmpeg_tool(f) => {
                    std::io::copy(&mut entry, &mut File::create(into.join(f))?)?;
                }
                _ => {}
            }
        }
        std::io::Result::Ok(())
    })();
    let _ = fs::remove_file(&tar_file);
    result.map_err(|e| bad(&e))
}

#[cfg(not(unix))]
fn extract_tar_xz(engine: Engine, _file: &Path, _into: &Path) -> Result<(), String> {
    Err(fill(t().package_broken, engine.name()))
}

/// En Linux nada es ejecutable si no se marca.
#[cfg(unix)]
fn make_executable(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            make_executable(&path)?;
        } else {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_dir: &Path) -> Result<(), String> {
    Ok(())
}

/// Suma publicada para `name` dentro del texto de un archivo de sumas.
pub fn find_sum(sums: &str, name: &str) -> Option<String> {
    let is_sum = |t: &&str| t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit());
    let listed = sums.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let sum = words.next().filter(is_sum)?;
        (words.next()?.trim_start_matches('*') == name).then_some(sum)
    });
    // Los archivos de un solo elemento (Deno) no siempre usan ese formato.
    let single = || {
        let mut all = sums.split_whitespace().filter(is_sum);
        let sum = all.next()?;
        (all.next().is_none() && sums.contains(name)).then_some(sum)
    };
    listed.or_else(single).map(str::to_ascii_lowercase)
}

fn stamp(engines: &Engines) -> PathBuf {
    engines.root().join("last-check")
}

pub fn is_stale(engines: &Engines, now: SystemTime) -> bool {
    let last = fs::read_to_string(stamp(engines))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .map(|s| UNIX_EPOCH + Duration::from_secs(s));
    last.is_none_or(|last| now.duration_since(last).is_ok_and(|age| age >= DAY))
}

pub fn mark_checked(engines: &Engines, now: SystemTime) {
    let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = fs::create_dir_all(engines.root());
    let _ = fs::write(stamp(engines), secs.to_string());
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::Duration;

    use sha2::{Digest, Sha256};

    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("md-engines-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sum(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    fn zip_with(dir: &Path, names: &[&str]) -> (PathBuf, String) {
        let path = dir.join("a.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for n in names {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"MZ").unwrap();
        }
        z.finish().unwrap();
        let s = sum(&std::fs::read(&path).unwrap());
        (path, s)
    }

    /// En Windows el paquete de ffmpeg es un zip; en Linux, un tar.xz.
    fn place_zip_as_ffmpeg(engines: &Engines, zip: &Path, sum: &str) {
        if cfg!(windows) {
            place(engines, Engine::Ffmpeg, zip, sum, "latest").unwrap();
        } else {
            #[cfg(unix)]
            {
                let tar_xz = pack_tar_xz(zip);
                place(engines, Engine::Ffmpeg, &tar_xz.0, &tar_xz.1, "latest").unwrap();
            }
        }
    }

    /// Reempaqueta los archivos de un zip de prueba como `.tar.xz`.
    #[cfg(unix)]
    fn pack_tar_xz(zip: &Path) -> (PathBuf, String) {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
        let mut builder = tar::Builder::new(Vec::new());
        for i in 0..archive.len() {
            let entry = archive.by_index(i).unwrap();
            let mut header = tar::Header::new_gnu();
            header.set_size(2);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, entry.name(), &b"MZ"[..]).unwrap();
        }
        let tar = builder.into_inner().unwrap();
        let path = zip.with_extension("tar.xz");
        let mut out = std::fs::File::create(&path).unwrap();
        lzma_rs::xz_compress(&mut std::io::Cursor::new(tar), &mut out).unwrap();
        let sum = sum(&std::fs::read(&path).unwrap());
        (path, sum)
    }

    #[cfg(unix)]
    #[test]
    fn lo_instalado_se_puede_ejecutar() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("permisos");
        let engines = Engines::new(d.join("bin"));
        std::fs::write(d.join("g.bin"), b"\x7fELF").unwrap();
        place(&engines, Engine::GalleryDl, &d.join("g.bin"), &sum(b"\x7fELF"), "v1").unwrap();
        let mode = std::fs::metadata(engines.path(Engine::GalleryDl).unwrap()).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
    }

    #[test]
    fn instala_exe_suelto() {
        let d = tmp("exe");
        let engines = Engines::new(d.join("bin"));
        std::fs::write(d.join("g.bin"), b"MZ").unwrap();
        place(&engines, Engine::GalleryDl, &d.join("g.bin"), &sum(b"MZ").to_uppercase(), "v1").unwrap();
        assert!(engines.path(Engine::GalleryDl).unwrap().is_file());
        assert_eq!(engines.version(Engine::GalleryDl).as_deref(), Some("v1"));
    }

    #[test]
    fn actualizar_conserva_la_version_anterior() {
        let d = tmp("anterior");
        let engines = Engines::new(d.join("bin"));
        std::fs::write(d.join("g.bin"), b"MZ").unwrap();
        for v in ["v1", "v2", "v3"] {
            place(&engines, Engine::GalleryDl, &d.join("g.bin"), &sum(b"MZ"), v).unwrap();
        }
        // Una descarga en marcha puede seguir usando la anterior.
        assert!(d.join("bin/gallery-dl/v2").is_dir());
        assert!(!d.join("bin/gallery-dl/v1").exists());
    }

    #[test]
    fn dos_instalaciones_a_la_vez_no_se_pisan() {
        let d = tmp("carrera");
        let engines = Engines::new(d.join("bin"));
        std::fs::write(d.join("g.bin"), vec![0u8; 2_000_000]).unwrap();
        let expected = sum(&vec![0u8; 2_000_000]);
        std::thread::scope(|s| {
            let threads: Vec<_> = (0..8)
                .map(|_| s.spawn(|| place(&engines, Engine::GalleryDl, &d.join("g.bin"), &expected, "v1")))
                .collect();
            for t in threads {
                t.join().unwrap().unwrap();
            }
        });
        assert!(engines.path(Engine::GalleryDl).is_some());
    }

    #[test]
    fn suma_incorrecta_no_instala() {
        let d = tmp("suma");
        let engines = Engines::new(d.join("bin"));
        std::fs::write(d.join("g.bin"), b"MZ").unwrap();
        assert!(place(&engines, Engine::GalleryDl, &d.join("g.bin"), &sum(b"otro"), "v1").is_err());
        assert_eq!(engines.path(Engine::GalleryDl), None);
    }

    #[test]
    fn instalacion_a_medias_no_cuenta() {
        let d = tmp("medias");
        let engines = Engines::new(d.join("bin"));
        let partial = d.join("bin/yt-dlp/v1.partial");
        std::fs::create_dir_all(&partial).unwrap();
        std::fs::write(partial.join(Engine::YtDlp.exe()), b"MZ").unwrap();
        assert_eq!(engines.path(Engine::YtDlp), None);
    }

    #[test]
    fn zip_de_ffmpeg_saca_solo_los_ejecutables() {
        let d = tmp("ffmpeg");
        let engines = Engines::new(d.join("bin"));
        let x = std::env::consts::EXE_SUFFIX;
        let names = [format!("x/bin/ffmpeg{x}"), format!("x/bin/ffprobe{x}"), format!("x/bin/ffplay{x}"), "x/doc/a.html".to_owned()];
        let (zip, s) = zip_with(&d, &names.each_ref().map(String::as_str));
        place_zip_as_ffmpeg(&engines, &zip, &s);
        let dir = engines.path(Engine::Ffmpeg).unwrap().parent().unwrap().to_owned();
        assert!(dir.join(format!("ffprobe{x}")).is_file());
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 2);
    }

    #[test]
    fn zip_con_rutas_fuera_se_rechaza() {
        let d = tmp("slip");
        let engines = Engines::new(d.join("bin"));
        let (zip, s) = zip_with(&d, &[Engine::YtDlp.exe(), "../../fuera.txt"]);
        assert!(place(&engines, Engine::YtDlp, &zip, &s, "v1").is_err());
        assert_eq!(engines.path(Engine::YtDlp), None);
        assert!(!d.join("bin/fuera.txt").exists());
    }

    #[test]
    #[ignore = "descarga unos 300 MB de internet"]
    fn instala_los_cuatro_de_verdad() {
        let engines = Engines::new(std::env::var_os("MULTIDOWN_BIN").map(PathBuf::from).unwrap_or_else(|| tmp("real")));
        for e in crate::engines::ALL {
            if engines.path(e).is_none() {
                install(&engines, e, &mut |_, _| {}).unwrap();
            }
            let flag = if e == Engine::Ffmpeg { "-version" } else { "--version" };
            let out = std::process::Command::new(engines.path(e).unwrap()).arg(flag).output().unwrap();
            assert!(out.status.success(), "{}", e.name());
            println!("{} {}", e.name(), String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or(""));
        }
    }

    #[test]
    fn lee_los_formatos_de_sumas() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let list = format!("{a}  yt-dlp.exe\n{b}  yt-dlp_win.zip\n");  // formato de las sumas
        assert_eq!(find_sum(&list, "yt-dlp_win.zip"), Some(b.clone()));
        let powershell = format!("Algorithm : SHA256\r\nHash      : {}\r\nPath      : C:\\a\\deno.zip\r\n", a.to_uppercase());
        assert_eq!(find_sum(&powershell, "deno.zip"), Some(a));
        assert_eq!(find_sum(&list, "otro.zip"), None);
    }

    #[test]
    fn actualiza_como_mucho_una_vez_al_dia() {
        let engines = Engines::new(tmp("dia").join("bin"));
        let now = SystemTime::now();
        assert!(is_stale(&engines, now));
        mark_checked(&engines, now);
        assert!(!is_stale(&engines, now + Duration::from_secs(23 * 3600)));
        assert!(is_stale(&engines, now + Duration::from_secs(25 * 3600)));
    }
}

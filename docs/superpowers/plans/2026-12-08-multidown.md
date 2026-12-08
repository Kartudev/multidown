# multidown Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** App de escritorio para Windows que descarga el contenido de un enlace de red social con un pegado y un clic.

**Architecture:** Un binario Rust con interfaz ferroiced (tiny-skia). yt-dlp, gallery-dl, ffmpeg y Deno se ejecutan como procesos aparte, instalados en `%LOCALAPPDATA%\multidown\bin`. La interfaz solo conoce los tipos propios de `probe` y `download`.

**Tech Stack:** Rust estable, iced 0.14.1 parcheado con ferroiced, serde/serde_json, ureq, sha2, zip, rfd.

**Spec:** `docs/superpowers/specs/2026-12-08-multidown-design.md`

## Global Constraints

- Ventana con el campo enfocado en menos de 300 ms (compilación release).
- Nada de red, procesos ni descargas antes del primer fotograma.
- Textos de la interfaz en español. Una sola pantalla: sin submenús ni pestañas.
- Sin degradados, emojis ni brillos; esquinas casi rectas (radio ≤ 3 px); un solo color de acento.
- iced `0.14.1`, `default-features = false`, features `tiny-skia`, `image`, `thread-pool`, `crisp`, `web-colors`. Sin `wgpu`.
- `[patch.crates-io]` a `https://github.com/Kartudev/ferroiced`, `rev = "3becf973141bdb4873ea2b9d8acab2bb603294ae"` (parchear todos los crates `iced*` que el árbol resuelva).
- La carpeta de compilación va fuera de OneDrive mediante la variable `CARGO_TARGET_DIR`; no se sube ninguna ruta personal.
- Licencia GPL-3.0-only en `Cargo.toml`.
- Todo proceso hijo se lanza con `CREATE_NO_WINDOW`.
- Ninguna función que bloquee se llama desde el hilo de la interfaz.

## Review Focus

1. Texto pegado con palabras alrededor, sin `https://` o con parámetros de rastreo: se extrae y reconoce el enlace (tarea 2).
2. Pegar otro enlace mientras se analiza el anterior: el resultado viejo se ignora (tarea 8).
3. Títulos con `: ? * | " < >`, emojis o 300 caracteres: el archivo se guarda con un nombre válido (tarea 7).
4. Enlace a una lista o perfil sin vídeo concreto: mensaje claro, nunca se descarga en masa (tarea 6).
5. Primera instalación cortada a medias: el motor no se da por instalado (tarea 5).

## Files

| Archivo | Responsabilidad |
|---|---|
| `src/main.rs`, `src/lib.rs` | Arranque; la biblioteca expone los módulos a las pruebas |
| `src/link.rs` | Extraer y clasificar el enlace |
| `src/config.rs` | Carpeta de destino y sesión |
| `src/engines/{mod,install,process}.rs` | Rutas, instalación, actualización, ejecución |
| `src/probe/{mod,ytdlp,gallery,error}.rs` | Análisis y tipos de resultado |
| `src/download.rs` | Descargar, progreso, cancelar |
| `src/ui/{mod,view,theme}.rs` | Estado, dibujo, aspecto |

Las pruebas van en módulos `#[cfg(test)]` junto al código. Cada tarea termina con `cargo test`, `cargo clippy -- -D warnings` y un commit.

---

### Task 1: Esqueleto y ventana que arranca rápido

**Files:** Create `Cargo.toml`, `src/main.rs`, `src/lib.rs`, `src/ui/{mod,view,theme}.rs`.

**Interfaces:** Produces `ui::run() -> iced::Result`.

- [ ] Crear el proyecto con las dependencias y el parche de ferroiced. Perfil release: `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`. `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
- [ ] Ventana 760×560 (mínimo 620×420) con título `multidown` y un campo «Pega un enlace» enfocado desde el inicio.
- [ ] Medición: con `MULTIDOWN_TIMING=<ruta>`, escribir en ese archivo los milisegundos desde `main` hasta el primer fotograma y salir.
- [ ] Verificar: `cargo tree -i iced_tiny_skia` muestra la fuente de ferroiced y `cargo tree -i wgpu` no encuentra nada.
- [ ] Verificar: 5 arranques release con la medición, mediana < 300 ms. Anotar el valor en el commit.

### Task 2: Reconocer enlaces

**Files:** Create `src/link.rs`.

**Interfaces:** Produces
`enum Site { YouTube, X, Instagram, TikTok, Facebook, Reddit, Pinterest, Twitch, Vimeo, Dailymotion, SoundCloud, LinkedIn, Bluesky, Tumblr, Snapchat, Threads, Other }`,
`struct Link { url: String, site: Site }`, `fn parse(text: &str) -> Option<Link>`.

- [ ] Escribir las pruebas y verlas fallar:

```rust
#[test] fn extrae_de_texto_compartido() {
    let l = parse("mira esto https://vm.tiktok.com/ZM123/ jaja").unwrap();
    assert_eq!((l.url.as_str(), l.site), ("https://vm.tiktok.com/ZM123/", Site::TikTok));
}
#[test] fn sin_esquema() { assert_eq!(parse("youtu.be/abc").unwrap().url, "https://youtu.be/abc"); }
#[test] fn quita_rastreo_y_conserva_v() {
    let l = parse("https://www.youtube.com/watch?v=abc&si=zz&utm_source=x").unwrap();
    assert_eq!(l.url, "https://www.youtube.com/watch?v=abc");
}
#[test] fn dominios() {
    for (u, s) in [("https://x.com/a/status/1", Site::X), ("https://twitter.com/a/status/1", Site::X),
        ("https://pin.it/a", Site::Pinterest), ("https://v.redd.it/a", Site::Reddit),
        ("https://fb.watch/a", Site::Facebook), ("https://bsky.app/profile/a/post/b", Site::Bluesky),
        ("https://threads.net/@a/post/b", Site::Threads), ("https://notx.com/a", Site::Other)] {
        assert_eq!(parse(u).unwrap().site, s, "{u}");
    }
}
#[test] fn no_es_enlace() { assert!(parse("hola mundo").is_none()); assert!(parse("file:///c:/x").is_none()); }
```

- [ ] Implementar. Parámetros que se quitan: `utm_*`, `si`, `igsh`, `igshid`, `fbclid`, y en X `s`, `t`. El dominio se compara completo o como subdominio. Solo `http` y `https`.

### Task 3: Configuración

**Files:** Create `src/config.rs`.

**Interfaces:** Produces `enum Session { None, Firefox, CookiesFile(PathBuf) }`, `struct Config { dest: PathBuf, session: Session }`, `Config::load_from(path: &Path) -> Config`, `Config::save_to(&self, path: &Path) -> std::io::Result<()>`, `fn config_path() -> PathBuf` (`%APPDATA%\multidown\config.json`).

- [ ] Pruebas: `ida_y_vuelta` (guardar y cargar da lo mismo), `archivo_roto_da_valores_por_defecto`, `destino_inexistente_vuelve_a_descargas`.
- [ ] Implementar; el destino por defecto es la carpeta Descargas del usuario.

### Task 4: Interpretar la salida de los motores

**Files:** Create `src/probe/{mod,ytdlp,gallery,error}.rs`.

**Interfaces:** Produces

```rust
pub struct Media { pub title: String, pub author: Option<String>, pub duration: Option<u32>,
                   pub thumbnail: Option<String>, pub content: Content }
pub enum Content { Video { video: Vec<VideoOption>, audio: Vec<AudioOption> }, Gallery(Vec<Item>) }
pub struct VideoOption { pub height: u32, pub label: String, pub bytes: Option<u64> }
pub enum AudioOption { Mp3(u32 /* kbps */), M4a }   // fn bytes(&self, ..) en la vista: guardar en AudioEntry
pub struct AudioEntry { pub kind: AudioOption, pub bytes: Option<u64> }  // `audio: Vec<AudioEntry>`
pub struct Item { pub index: usize /* desde 1 */, pub kind: ItemKind, pub preview: Option<String> }
pub enum ItemKind { Image, Video, Gif }
pub enum ProbeError { NeedsLogin, Unsupported, Offline, Outdated, Playlist, Engine(String) }

ytdlp::parse(json: &str) -> Result<Media, ProbeError>
gallery::parse(json: &str) -> Result<Media, ProbeError>
error::classify(stderr: &str) -> ProbeError
```

- [ ] Pruebas de `ytdlp` con un JSON mínimo escrito en la prueba (`duration: 100`; formatos 1080 h264 y vp9, 720, audio m4a de 1 000 000 bytes, un storyboard `vcodec:"none", acodec:"none"`):
  - `una_opcion_por_altura_de_mayor_a_menor` → alturas `[1080, 720]`
  - `suma_audio_al_tamano` → bytes del vídeo + 1 000 000
  - `estima_con_tbr_si_no_hay_tamano` → `tbr * 1000 / 8 * duration`
  - `vertical_se_etiqueta_por_el_lado_corto` → 1080×1920 da etiqueta `1080p`, `height == 1920`
  - `audio_ofrece_mp3_320_192_y_m4a` → MP3 320 = 4 000 000 bytes
  - `lista_da_error_playlist` → `{"_type":"playlist"}` → `ProbeError::Playlist`
- [ ] Pruebas de `gallery` (`-j` devuelve un array de mensajes: `[2, meta]` datos del post, `[3, url, meta]` un archivo, `[-1, {error, message}]` fallo):
  - `tres_fotos_numeradas` → índices `[1,2,3]`, todas `Image`
  - `tipo_por_extension_y_gif_de_x` → `extension:"mp4"` es `Video`; con `type:"animated_gif"` es `Gif`
  - `sin_archivos_es_unsupported`, `error_de_login` → `NeedsLogin`
- [ ] Pruebas de `classify`: `login required`, `Sign in to confirm`, `--cookies` → `NeedsLogin`; `Unsupported URL` → `Unsupported`; `getaddrinfo failed`, `Failed to resolve` → `Offline`; `Unable to extract` → `Outdated`; otro texto → `Engine(texto)`.
- [ ] Capturar una salida real de cada motor (vídeo público) y comprobar que se interpreta; recortar y guardar en `tests/fixtures/` sin cookies ni URLs firmadas.

### Task 5: Instalar, actualizar y ejecutar motores

**Files:** Create `src/engines/{mod,install,process}.rs`.

**Interfaces:** Produces
`enum Engine { YtDlp, GalleryDl, Ffmpeg, Deno }`, `Engines::new(root: PathBuf)`, `Engines::path(&self, Engine) -> Option<PathBuf>`,
`install(engines: &Engines, e: Engine, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String>`,
`update_if_stale(engines: &Engines, now: SystemTime) -> Result<(), String>`,
`process::command(exe: &Path) -> std::process::Command`, `process::kill_tree(pid: u32)`.

Orígenes (todos con suma publicada, que es obligatoria):

| Motor | Archivo | Suma |
|---|---|---|
| yt-dlp | GitHub `yt-dlp/yt-dlp`, `yt-dlp_win.zip` | `SHA2-256SUMS` |
| gallery-dl | Codeberg `mikf/gallery-dl` (API `/api/v1/repos/mikf/gallery-dl/releases/latest`), `gallery-dl.exe` | `SHA256SUMS` |
| ffmpeg | GitHub `yt-dlp/FFmpeg-Builds`, `ffmpeg-master-latest-win64-gpl.zip` | `checksums.sha256` |
| Deno | GitHub `denoland/deno`, `deno-x86_64-pc-windows-msvc.zip` | `.zip.sha256sum` |

- [ ] Pruebas (sin red, la instalación recibe los bytes ya descargados en una función interna `place(root, e, bytes, expected_sha256)`):
  - `suma_incorrecta_no_instala`
  - `instalacion_a_medias_no_cuenta` → una carpeta `<motor>.partial` deja `path()` en `None`
  - `zip_con_rutas_fuera_se_rechaza`
  - `actualiza_como_mucho_una_vez_al_dia`
- [ ] Implementar: extraer en `.partial` y renombrar al final. La actualización instala en una carpeta con la versión y cambia un archivo puntero, para no tocar un ejecutable en uso. Solo yt-dlp y gallery-dl se actualizan solos.
- [ ] Prueba real manual (`#[ignore]`): instalar los cuatro en una carpeta temporal y ejecutar `--version`.

### Task 6: Analizar un enlace

**Files:** Modify `src/probe/mod.rs`.

**Interfaces:** Consumes `Link`, `Config`, `Engines`, parsers. Produces
`enum Backend { YtDlp, Gallery }`, `fn order(link: &Link) -> Vec<Backend>`,
`fn probe(link: &Link, cfg: &Config, engines: &Engines, cancel: &CancelFlag) -> Result<(Media, Backend), ProbeError>`
con `type CancelFlag = Arc<AtomicBool>`.

Orden: YouTube, Twitch, Vimeo, Dailymotion, SoundCloud, LinkedIn, Other → `[YtDlp]`. X → `[Gallery]`. Reddit, Facebook, Snapchat → `[YtDlp, Gallery]`. Instagram `/reel/` y TikTok salvo `/photo/` → `[YtDlp, Gallery]`; resto de Instagram, TikTok `/photo/`, Pinterest, Bluesky, Tumblr → `[Gallery, YtDlp]`. Threads → vacío, `Unsupported`.

- [ ] Pruebas: `orden_por_sitio_y_ruta` (los casos de arriba), `args_ytdlp` (contienen `-J`, `--no-playlist`, `--flat-playlist`, `--js-runtimes deno:<ruta>`), `args_gallery` (`-j`, `--range 1-50`), `cookies_segun_sesion` (`--cookies-from-browser firefox` / `--cookies <ruta>` / nada), `needs_login_gana_a_unsupported` al combinar los dos errores.
- [ ] Implementar. El enlace va siempre después de `--`. Límite de 60 s; `cancel` mata el árbol de procesos. Si gallery-dl devuelve una URL `ytdl:`, pasar a yt-dlp.

### Task 7: Descargar

**Files:** Create `src/download.rs`.

**Interfaces:** Produces

```rust
pub enum Choice { Video(u32 /* height */), Audio(AudioOption), Thumbnail,
                  Item(usize), AllItems, ItemAsGif(usize) }
pub struct Progress { pub done: u64, pub total: Option<u64>, pub speed: Option<f64>, pub eta: Option<u32> }
pub fn run(req: &Request, engines: &Engines, cancel: &CancelFlag,
           on: &mut dyn FnMut(Progress)) -> Result<Vec<PathBuf>, String>
// Request { link: Link, backend: Backend, choice: Choice, config: Config, thumbnail: Option<String> }
```

- [ ] Pruebas:
  - `args_video` → `-f bv*[height=1080]+ba/b[height=1080]`, `-S vcodec:h264,ext`, `--merge-output-format mp4`
  - `args_audio` → `-x --audio-format mp3 --audio-quality 320K`; M4A `-f ba[ext=m4a]/ba --audio-format m4a`
  - `args_item` → gallery-dl `--range 3 -D <tmp>`
  - `lee_progreso` → `"MD|50|100|10.5|3"` y la variante con `NA`
  - `no_sobrescribe` → existente `a.mp4` produce `a (2).mp4`
  - `nombre_valido` → título `¿Qué? "a:b*c|<d>" 🎉` + 300 letras da un nombre sin `<>:"/\|?*` y de ≤ 180 bytes antes de la extensión
  - `cancelar_borra_temporales`
- [ ] Implementar: descargar en `<destino>\.multidown-<id>\` y mover al terminar; la carpeta se borra siempre. Plantilla de yt-dlp `%(title).150B [%(id)s].%(ext)s` con `--windows-filenames`; progreso con `--newline --progress-template "download:MD|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s"`. GIF: convertir el MP4 con ffmpeg (`palettegen`/`paletteuse`).

### Task 8: Interfaz principal

**Files:** Modify `src/ui/{mod,view}.rs`.

**Interfaces:** Consumes todo lo anterior. Produces `struct App`, `enum Message`, `App::update(&mut self, Message) -> iced::Task<Message>`.

- [ ] Pruebas de estado:
  - `pegar_enlace_empieza_el_analisis_sin_boton`
  - `resultado_viejo_se_ignora` → cada análisis lleva un número; `Probed(1, ..)` tras lanzar el 2 no cambia nada
  - `texto_sin_enlace_no_analiza`
  - `portapapeles_al_abrir_solo_si_es_sitio_conocido` (`Site::Other` no)
  - `otro_enlace_no_corta_descargas_en_marcha`
- [ ] Implementar la pantalla del diseño: cabecera con carpeta de destino, campo, ficha (miniatura, título, sitio · autor · duración), columnas VÍDEO MP4 / AUDIO / OTROS, cuadrícula con «Todas» para galerías (y «GIF» en los elementos `Gif`), lista de descargas con progreso, «cancelar», «Abrir», «Mostrar en carpeta».
- [ ] Ctrl+V global sustituye el campo. El portapapeles se lee después del primer fotograma. Los procesos van en hilos propios y avisan por canal con `Task::run`. Las miniaturas se cargan después de las opciones y se reducen antes de dibujarlas.

### Task 9: Motores, errores, sesión y aspecto

**Files:** Modify `src/ui/{mod,view,theme}.rs`; Create `assets/` (una tipografía con licencia OFL y su texto).

- [ ] Pruebas: `enlace_pegado_sin_motor_espera_y_sigue`, `cada_error_tiene_frase_y_accion`.
- [ ] Instalación en segundo plano tras el primer fotograma, con una línea de estado y «reintentar»; luego `update_if_stale`, nunca con descargas activas.
- [ ] Frases: «Esta publicación pide iniciar sesión» [Usar Firefox] [Elegir cookies.txt]; «Enlace no compatible»; «Sin conexión» [reintentar]; «El motor está desactualizado» [actualizar]; «Eso es una lista o un perfil: pega el enlace de una publicación». Botón «copiar detalle».
- [ ] Selector de carpeta con `rfd`, guardado en configuración. Tema claro u oscuro según Windows. Fondo plano, tinta oscura, un acento, tamaños alineados en columna.
- [ ] Capturas de los estados vacío, vídeo, galería y error en ambos temas para revisión del usuario.

### Task 10: Prueba real y entrega

**Files:** Modify `README.md`.

- [ ] Probar a mano un enlace público de cada sitio de `Site` (menos Threads) y anotar en el README cuáles funcionan, cuáles piden sesión y cuáles fallan.
- [ ] Repetir la medición de arranque en release.
- [ ] README: uso, qué se descarga en el primer arranque y desde dónde, licencias de los motores.
- [ ] Dejar el `.exe` compilado. Publicar la release en GitHub solo cuando el usuario lo confirme.

# multidown

Pega un enlace y descarga el vídeo, el audio o las imágenes. App de escritorio para Windows escrita en Rust.

## Descargar

Baja `multidown.exe` de la [última publicación](https://github.com/Kartudev/multidown/releases/latest). Es portable, no hay que instalar nada. Como no está firmado, Windows puede avisar la primera vez: «Más información» → «Ejecutar de todas formas».

## Uso

1. Abre `multidown.exe`. Si tienes un enlace copiado, se analiza solo; si no, pégalo con Ctrl+V.
2. Haz clic en la opción que quieras. Se guarda en tu carpeta de Descargas (se puede cambiar arriba a la derecha).

Las listas, perfiles y tablones no se descargan: pega el enlace de una publicación concreta.

## Primer arranque

La app descarga estos programas a `%LOCALAPPDATA%\multidown\bin` (unos 300 MB de descarga, unos 500 MB en disco) y comprueba la suma publicada de cada uno. yt-dlp y gallery-dl se actualizan solos, como mucho una vez al día.

| Programa | Origen | Licencia |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | GitHub | Unlicense (el binario incluye componentes con otras licencias) |
| [gallery-dl](https://codeberg.org/mikf/gallery-dl) | Codeberg | GPL-2.0 |
| [ffmpeg](https://github.com/yt-dlp/FFmpeg-Builds) | compilación de yt-dlp | GPL |
| [Deno](https://github.com/denoland/deno) | GitHub | MIT |

## Estado por red

Probado el 8 de diciembre de 2026 con un enlace público y sin iniciar sesión. Las webs cambian a menudo.

| Red | Resultado |
|---|---|
| YouTube | Funciona. Tras muchas peticiones seguidas puede pedir sesión |
| X | Funciona (vídeo y foto) |
| Instagram | Funciona con reels y vídeos públicos probados; otras publicaciones pueden pedir sesión |
| TikTok, Facebook, LinkedIn | Funciona el análisis |
| Pinterest, Bluesky, SoundCloud, Twitch | Funciona |
| Reddit | Pide sesión (bloquea las visitas anónimas) |
| Vimeo | La web rechaza las visitas anónimas (403); la app lo explica y ofrece usar tu sesión |
| Dailymotion | Funciona |
| Tumblr | Falla cuando se agota la clave pública de gallery-dl; la app pide probar más tarde |
| Snapchat Spotlight | Falló con el enlace probado: yt-dlp y gallery-dl no leen la página |
| Threads | No compatible |

**Sesión:** cuando una web la pide, la app ofrece los navegadores que encuentra (Firefox, LibreWolf, Waterfox, Zen, Chrome, Edge, Brave, Opera, Vivaldi y Chromium) o un archivo `cookies.txt`. En Windows, Chrome, Edge y Brave suelen cifrar sus cookies de forma que no se pueden leer; Firefox y sus derivados funcionan mejor. La app no copia ni guarda las cookies, solo recuerda cuál elegiste. Si eliges un `cookies.txt`, los propios motores pueden reescribirlo para renovar la sesión.

**Actualizaciones:** al abrir, la app consulta las publicaciones de GitHub. Si hay una versión nueva, el botón junto al nombre la descarga, comprueba su suma SHA-256, sustituye el `.exe` y la reinicia. La 0.1.0 no lo tiene: desde ella hay que bajar la nueva a mano.

**Idioma:** el de Windows, entre español, inglés, francés, alemán, portugués e italiano. Con cualquier otro, inglés.

## Linux

`multidown-linux-x86_64` es un solo ejecutable (glibc 2.31 o superior, X11 o Wayland). Dale permiso de ejecución (`chmod +x`) y ábrelo. La primera vez descarga los mismos cuatro motores en `~/.local/share/multidown/bin`.

- «Abrir» y «Mostrar en carpeta» usan `xdg-open`.
- El selector de carpeta y de `cookies.txt` necesita `xdg-desktop-portal` (viene con GNOME y KDE).
- Las sesiones se leen de los navegadores que haya en el `PATH`; Firefox también se busca en Snap y Flatpak.
- Se compila con `scripts/build-linux.sh`.

## Compilar

```powershell
cargo build --release
```

Si la carpeta del proyecto está sincronizada (OneDrive, Dropbox), apunta `CARGO_TARGET_DIR` fuera de ella.

La interfaz usa [ferroiced](https://github.com/Kartudev/ferroiced), un fork de iced.

## Licencia

[GPL-3.0](LICENSE)

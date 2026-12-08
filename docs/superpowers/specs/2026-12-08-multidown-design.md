# multidown: diseño

## Para qué

Pegar un enlace de una red social y descargar su contenido. La rapidez y la comodidad van por delante de todo lo demás.

## Objetivos

- La ventana aparece con el campo de enlace listo para pegar en menos de 300 ms (se mide en cada versión).
- Al pegar, el análisis empieza solo, sin botón.
- Todas las opciones de descarga se ven en la misma pantalla, sin submenús ni pestañas.
- Interfaz cuidada y con carácter propio, sin que cueste tiempo de arranque.

## Fuera de la primera versión

Threads, descarga de listas y perfiles enteros, historial, macOS y Linux, contenido con DRM.

## Lo que haría fracasar el proyecto

- Que tarde en abrir o que haga algo antes de dejar pegar.
- Que parezca una plantilla: degradados, tarjetas redondeadas por todas partes, emojis, brillos.
- Que un fallo de una web se muestre como un error ilegible o deje la app colgada.

## Enfoques considerados

| Enfoque | A favor | En contra |
|---|---|---|
| **Lanzar yt-dlp y gallery-dl como programas aparte (elegido)** | Cubre muchas redes, se actualiza sin recompilar, la ventana no depende de ellos | Cada análisis arranca un proceso |
| Incrustar Python dentro de la app | Un proceso menos | Arranque más lento y empaquetado frágil |
| Extractores propios en Rust | El más rápido | Habría que arreglarlos cada vez que cambia una web |

Interfaz: Rust con ferroiced (elegido) frente a C# + WPF, Tauri y PyQt6.

## Pantalla

Una sola ventana.

```
 multidown                                   Guardar en: Descargas  [cambiar]
 ┌──────────────────────────────────────────────────────────────────────────┐
 │ Pega un enlace                                                           │
 └──────────────────────────────────────────────────────────────────────────┘

 [miniatura]  Título del vídeo
              youtube · canal · 12:34

 VÍDEO MP4                 AUDIO                  OTROS
 2160p      1,2 GB         MP3 320    28 MB       Miniatura  JPG
 1080p      310 MB         MP3 192    17 MB
  720p      180 MB         M4A orig.  12 MB
  480p       95 MB

 ▓▓▓▓▓▓▓▓▓▓░░░░░░  62 %  8,4 MB/s  0:21        [cancelar]
```

- Un clic en una opción empieza a descargar. No hay botón de confirmar.
- Fotos y carruseles: cuadrícula de miniaturas, clic para bajar una, y un botón «Todas». Se guardan como archivos sueltos, no en ZIP.
- Al terminar: «Abrir» y «Mostrar en carpeta».
- Pegar otro enlace sustituye lo que se ve. Las descargas en marcha siguen y se listan abajo.
- Ctrl+V funciona aunque el campo no tenga el foco.
- Si al abrir hay un enlace compatible en el portapapeles, se analiza directamente.
- Textos en español.

Aspecto: fondo plano, tinta oscura, un solo color de acento, esquinas casi rectas, tamaños alineados en columna, tipografía incluida en el ejecutable. Tema claro u oscuro según Windows.

## Piezas

| Pieza | Qué hace | Depende de |
|---|---|---|
| `ui` | Dibuja la ventana y recoge acciones | ferroiced |
| `link` | Reconoce la red a partir del enlace | nada |
| `probe` | Pide los datos a un motor y los convierte en una lista de opciones | `engines` |
| `download` | Ejecuta una descarga, informa del progreso y permite cancelar | `engines` |
| `engines` | Localiza, instala, actualiza y lanza los programas externos | red y disco |
| `config` | Carpeta de destino y sesión elegida | disco |

`probe` y `download` entregan tipos propios. La interfaz no conoce el formato de salida de yt-dlp ni de gallery-dl.

### Qué motor se usa

- YouTube, Twitch, Vimeo, Dailymotion, SoundCloud, LinkedIn: yt-dlp.
- Pinterest, Instagram, X, Reddit, TikTok, Facebook, Bluesky, Tumblr, Snapchat: el que corresponda al contenido. Se prueba primero el más probable según el enlace y, si no devuelve nada, el otro.
- Un enlace desconocido se intenta con yt-dlp.

### Programas externos

- yt-dlp, gallery-dl, ffmpeg y Deno se descargan la primera vez desde sus publicaciones oficiales a `%LOCALAPPDATA%\multidown\bin`, comprobando la suma de verificación cuando se publica.
- La descarga ocurre en segundo plano: la ventana se puede usar y el análisis espera a que esté lista.
- De yt-dlp se usa la versión en carpeta, no el `.exe` único, que tarda más en arrancar.
- yt-dlp y gallery-dl se actualizan en segundo plano, como mucho una vez al día. Una actualización nunca interrumpe una descarga.

### Sesión (cookies)

Chrome y Edge cifran sus cookies en Windows y los motores no suelen poder leerlas. Se admite Firefox o un archivo `cookies.txt` elegido por el usuario. Solo se pide cuando una web lo exige, y la app no copia ni guarda las cookies.

## Errores

Cada fallo se muestra en una frase con la acción posible: «Esta publicación pide iniciar sesión [elegir sesión]», «Enlace no compatible», «Sin conexión [reintentar]», «El motor está desactualizado [actualizar]». El texto original del motor queda disponible para copiar. Cancelar borra los archivos a medias. Un archivo existente no se sobrescribe: se numera.

## Comprobación

- Pruebas automáticas de `link` y `probe` con salidas reales de los motores guardadas como ejemplos.
- Pruebas contra las webs reales aparte, a mano, porque cambian solas.
- Medición del tiempo hasta la primera pantalla en la compilación final.

## Entrega

Un `.exe` portable en las publicaciones de GitHub. Licencia GPL-3.0. ferroiced se usa mediante `[patch.crates-io]` fijado a un commit concreto.

## Decisiones propuestas, pendientes de tu visto bueno

1. Los motores se descargan en el primer uso en vez de ir dentro del ejecutable.
2. El portapapeles se analiza solo al abrir.
3. Las listas de reproducción quedan fuera: un enlace a un vídeo de una lista baja solo ese vídeo.
4. Las fotos se guardan sueltas.

## Queda a criterio de quien programe

Colores y tipografía exactos, formato del archivo de configuración, organización interna de cada módulo y la ubicación de la carpeta de compilación (fuera de OneDrive).

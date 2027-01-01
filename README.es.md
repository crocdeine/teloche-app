<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/logo-sombre.svg">
    <img src="images/logo-clair.svg" alt="Téloche" width="420">
  </picture>
</p>

<p align="center">
  Reproductor de IPTV para Mac y iPhone. Téloche reúne los flujos de tus fuentes para mostrar cada canal una sola vez, mide su calidad real y pasa a otro flujo cuando la imagen falla. No hay ningún servidor de Téloche: todo ocurre en tu dispositivo.
</p>

<p align="center">
  <a href="https://github.com/crocdeine/teloche-app/releases/latest"><img src="https://img.shields.io/badge/versión-0.3-FF9F0A" alt="versión 0.3"></a>
  <img src="https://img.shields.io/badge/macOS-14%2B-0A84FF?logo=apple" alt="macOS 14+">
  <img src="https://img.shields.io/badge/iOS-17%2B-0A84FF?logo=apple" alt="iOS 17+">
  <img src="https://img.shields.io/badge/SwiftUI-F05138?logo=swift&amp;logoColor=white" alt="SwiftUI">
  <img src="https://img.shields.io/badge/Rust-B7410E?logo=rust&amp;logoColor=white" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/MPL--2.0-30D158" alt="MPL-2.0"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <b>Español</b> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="#cómo-funciona">Cómo funciona</a> •
  <a href="#funciones">Funciones</a> •
  <a href="#instalación">Instalación</a> •
  <a href="#primeros-ajustes">Primeros ajustes</a> •
  <a href="#preguntas-frecuentes">Preguntas frecuentes</a>
</p>

<p align="center">
  <img src="images/apercu-es.svg" alt="Téloche en Mac y iPhone" width="100%">
  <br><sub>Ilustración de la pantalla de inicio. Los canales y los programas son inventados.</sub>
</p>

> **Téloche no proporciona canales, películas ni listas.** Tú añades tus propias fuentes, que debes tener derecho a usar.

> **Versión 0.3.** Téloche aún es joven: algunas funciones se han probado en pocos dispositivos, consulta [Estado del proyecto](#estado-del-proyecto). La app está disponible en español, inglés, francés, alemán y chino simplificado.

## Cómo funciona

<p align="center"><img src="images/etapes-es.svg" alt="Añadir, reconocer, medir, ver" width="100%"></p>

1. **Añadir**: introduces una cuenta Xtream o una lista M3U (dirección o archivo). Puedes añadir varias.
2. **Reconocer**: Téloche limpia los nombres y los compara con sus diccionarios, uno por país. «FR | Ejemplo 1 FHD» y «Ejemplo 1 HD» se convierten en un solo canal, «Ejemplo 1». En caso de duda, te pregunta en lugar de adivinar.
3. **Medir**: abre los flujos de uno en uno, sin imagen ni sonido, para leer su resolución real. Un flujo llamado «4K» pero medido en 1080 aparece como FHD.
4. **Ver**: reproduce el mejor flujo. Si la imagen se pone negra o se corta, pasa a otro flujo del mismo canal. Si se congela, el botón «Otro flujo» se ilumina y tú decides.

## Funciones

<table>
<tr>
<td valign="top" width="50%">

### 📺 Televisión

- Elección de la calidad, el proveedor, la pista de audio y los subtítulos
- Botón «Otro flujo» si hay problemas de sonido o de carga
- Guía de TV (XMLTV): programa actual, programación por canal, «Esta noche», recordatorios
- Ver programas pasados, si tu fuente Xtream los archiva
- Grabación del canal que ves, sin recodificar
- Canales ordenados por categoría o por paquete, en tarjetas o en lista
- Favoritos, canales recientes y canales que puedes renombrar, ocultar u ordenar
- Eventos en directo agrupados por tema

</td>
<td valign="top" width="50%">

### 🎬 Películas y series (fuentes Xtream)

- Todas las versiones de un título en una sola ficha, con elección de idioma y calidad
- Reanudación, títulos vistos, lista personal
- Episodio siguiente automático, recordatorio «¿Dónde me quedé?», aviso de episodios que faltan
- Con tus propias claves gratuitas: fichas y puntuaciones (TMDB), subtítulos (OpenSubtitles)

</td>
</tr>
<tr>
<td valign="top" colspan="2">

### 💻 Mac y iPhone

- **Mac**: ventana pequeña siempre visible, búsqueda rápida con ⌘K, lista de canales con ⌘L
- **iPhone**: mando a distancia del Mac por la red local, radio con la pantalla bloqueada
- Canales favoritos en Spotlight, copia de seguridad automática de tus ajustes y correcciones

</td>
</tr>
</table>

## Instalación

Descarga la última versión desde la [página de versiones](https://github.com/crocdeine/teloche-app/releases/latest). Téloche no está en el App Store ni está firmada con una cuenta de desarrollador de Apple de pago, así que tu Mac y tu iPhone piden un paso más.

### Mac (.dmg)

Necesitas un Mac con chip de Apple (los Mac con Intel no son compatibles) y macOS 14 o posterior.

1. Abre el archivo `.dmg` y arrastra **Téloche** a **Aplicaciones**.
2. Abre Téloche. macOS indica que no ha podido verificar la app: cierra el aviso.
3. Ve a **Ajustes del Sistema → Privacidad y seguridad**, baja y haz clic en **Abrir igualmente** junto a Téloche. Solo hay que hacerlo una vez por versión.

Tras una actualización, macOS puede pedir la contraseña de tu Mac para que Téloche lea tus cuentas guardadas: escríbela y haz clic en **Permitir siempre**.

### iPhone (.ipa)

Necesitas iOS 17 o posterior. Un iPhone solo acepta apps firmadas, así que el archivo `.ipa` debe firmarse con tu propia cuenta de Apple mediante una herramienta como [AltStore](https://altstore.io), [SideStore](https://sidestore.io) o [Sideloadly](https://sideloadly.io). Con una cuenta de Apple gratuita, la app debe renovarse cada 7 días; estas herramientas pueden hacerlo por ti.

También puedes compilarla tú con Xcode, como se explica a continuación.

### Compilar desde el código

Necesitas Xcode (desarrollado con la versión 27.3), [Rust](https://rustup.rs) estable (desarrollado con la versión 1.99) y una cuenta de Apple; basta con una gratuita.

```bash
git clone https://github.com/crocdeine/teloche-app.git
cd teloche-app
rustup target add aarch64-apple-darwin aarch64-apple-ios
bash outils/recuperer-vlckit.sh   # VLCKit, ~340 MB
open apple/Teloche.xcodeproj
```

En Xcode, selecciona el target **Teloche** → **Signing & Capabilities**, elige tu equipo y sustituye el identificador de la app por el tuyo. Selecciona tu Mac o tu iPhone y ejecuta con ⌘R. El núcleo en Rust se compila solo; la primera vez tarda más.

## Primeros ajustes

Al abrir la app por primera vez, elige tu país y luego abre **Ajustes → Fuentes → Añadir una fuente…** Los canales de los países que no has elegido se agrupan al final, en «Otros países». La app sigue el idioma de tu dispositivo; puedes cambiarlo en **Ajustes → Idioma**.

| Tipo | Qué introducir |
|---|---|
| Cuenta Xtream | Servidor, usuario, contraseña |
| Lista (dirección) | Dirección de la lista M3U |
| Lista (archivo) | Archivo M3U en el dispositivo |

Todo lo demás es opcional:

| Ajuste | Para qué sirve |
|---|---|
| Guías de TV | Añadir una guía XMLTV externa o corregir su desfase horario |
| Reproducción | Limitar la calidad para ahorrar datos |
| Películas y series (TMDB) | Clave de [TMDB](https://www.themoviedb.org/settings/api): fichas, puntuaciones y plataformas |
| Subtítulos | Clave de [OpenSubtitles](https://www.opensubtitles.com/consumers) e idioma de búsqueda |
| Logotipos | Importar tus propios logotipos de canales; la app no incluye ninguno |

## ⚠️ Seguridad y privacidad

**Tus credenciales.** Los nombres de usuario, las contraseñas y las claves se guardan en el Llavero del dispositivo. No entran en la copia de seguridad ni en el registro de la app.

**Una limitación del protocolo Xtream.** Incluye el usuario y la contraseña en la dirección de cada flujo. Si tu fuente usa `http://` en lugar de `https://`, circulan sin cifrar por la red. Usa una contraseña que no emplees en ningún otro sitio y **no publiques nunca una dirección de flujo**, ni siquiera para informar de un problema.

**Con qué se conecta la app.** Téloche no tiene cuentas, ni servidor, ni seguimiento, pero se conecta a:

| Servicio | Cuándo |
|---|---|
| Tus fuentes y guías | Listas, reproducción, guía de TV, imágenes |
| TMDB | Si has introducido una clave: búsqueda de los títulos de tus películas y series, imágenes |
| IMDb | Descarga el archivo público de puntuaciones, una vez por semana como máximo |
| TheIntroDB | Durante un episodio reconocido, para ofrecer saltar la intro (se puede desactivar en los ajustes) |
| OpenSubtitles | Cuando buscas subtítulos, con tu clave |

## Preguntas frecuentes

<details>
<summary><b>¿Por qué un mensaje dice que la conexión está ocupada?</b></summary>

Muchas fuentes solo permiten una conexión a la vez. Téloche respeta ese límite, que puedes ajustar en **Ajustes → Fuentes**.

</details>

<details>
<summary><b>¿Por qué un canal aparece en «Otros»?</b></summary>

No se ha reconocido su nombre. Puedes asociarlo tú con el botón **Asociación** de la fuente; tu corrección se conserva.

</details>

<details>
<summary><b>¿Y Android, Windows o los televisores?</b></summary>

Por ahora no. Se estudian versiones para televisor, sin fecha.

</details>

<details>
<summary><b>¿Cómo informo de un problema?</b></summary>

Abre una [issue](https://github.com/crocdeine/teloche-app/issues), en inglés o francés, con tu versión de macOS o iOS y lo que hiciste. No incluyas nunca una dirección de flujo, credenciales ni una lista.

</details>

## Arquitectura

```
coeur/      Núcleo en Rust: fuentes, reconocimiento, mediciones, guía, base SQLite
apple/      App SwiftUI para Mac y iPhone, reproducción con VLCKit
donnees/    Diccionarios de canales, un archivo por país
outils/     Los dos scripts necesarios para compilar la app
images/     Logotipo e ilustraciones de esta página
```

El núcleo contiene toda la lógica; la app se encarga de la pantalla y la reproducción. [UniFFI](https://github.com/mozilla/uniffi-rs) une ambos. Los nombres y comentarios del código están en francés. Para ejecutar las pruebas del núcleo: `cd coeur && cargo test`.

## Estado del proyecto

Téloche es un proyecto personal. La televisión es la parte más madura. Las películas y las series son más recientes. Pasar un canal del Mac al iPhone (Handoff) y los subtítulos de OpenSubtitles están escritos, pero aún no se han probado en condiciones reales. Las traducciones no han sido revisadas por hablantes nativos: las correcciones son bienvenidas.

## Licencia y créditos

Código con licencia [MPL-2.0](LICENSE). Componentes usados y sus licencias: [THIRD-PARTY.md](THIRD-PARTY.md) (en inglés).

- Reproducción de vídeo: [VLCKit](https://code.videolan.org/videolan/VLCKit), de VideoLAN (LGPL-2.1)
- Datos de los canales: [iptv-org](https://github.com/iptv-org/database)
- This product uses the TMDB API but is not endorsed or certified by TMDB.
- Plataformas de streaming: datos de JustWatch.
- Puntuaciones de IMDb: archivos públicos de [IMDb](https://developer.imdb.com/non-commercial-datasets/), solo para uso personal y no comercial.

Los nombres de los canales y servicios pertenecen a sus propietarios. Téloche no está afiliada a ninguno de ellos.

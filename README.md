<div align="center">

<img src=".assets/banner.png" alt="DiscFast" width="100%" />

<br />

![Versión](https://img.shields.io/badge/versión-0.8.2-fb7185?style=flat-square&labelColor=150f14)
![Plataforma](https://img.shields.io/badge/Windows%20%7C%20Linux-x64-5fd7ff?style=flat-square&labelColor=150f14)
![Idioma](https://img.shields.io/badge/idioma-castellano-ffb454?style=flat-square&labelColor=150f14)
![NitroFAST](https://img.shields.io/badge/NitroFAST-incluido-a06bff?style=flat-square&labelColor=150f14)
![RAM](https://img.shields.io/badge/RAM-~30%20MB-34e0a1?style=flat-square&labelColor=150f14)
![Rust](https://img.shields.io/badge/hecho%20con-Rust%20%2B%20iced-ff8a5c?style=flat-square&labelColor=150f14)
![Licencia](https://img.shields.io/badge/licencia-GPL--3.0-5b8dff?style=flat-square&labelColor=150f14)

**Discord nativo, ligero y en castellano.**
Sin navegador dentro: arranca al instante, gasta unos 30 MB de RAM y trae NitroFAST de serie.

<sub><a href="#-english">English below</a></sub>

</div>

---

## 🎯 Qué es

DiscFast es un cliente de Discord para Windows y Linux escrito en **Rust**. No es la web de
Discord metida en un Chromium como la app oficial: habla directamente con Discord y
dibuja su propia ventana, como un juego. Por eso abre en un instante y se queda en
**~30 MB de RAM**, donde la app oficial ronda los **700 MB**.

Servidores, mensajes directos, amigos, voz, vídeo, compartir pantalla, GIFs, stickers…
Si sabes usar Discord, ya sabes usar DiscFast. Y todo en **castellano** desde el primer
arranque.

<p align="center">
  <img src="docs/capturas/servidor.jpg" width="49%" alt="DiscFast en un servidor">
  <img src="docs/capturas/mensajes-directos.jpg" width="49%" alt="Mensajes directos">
  <img src="docs/capturas/inicio-sesion.jpg" width="49%" alt="Inicio de sesión con código QR">
  <img src="docs/capturas/ajustes-voz.jpg" width="49%" alt="Ajustes de voz y vídeo">
</p>

## 📥 Descarga

Siempre la última versión, con un clic:

| Descarga | Para qué |
|---|---|
| **[⬇️ Instalador](https://github.com/PoxiiTV/DiscFast/releases/latest/download/DiscFast-windows-x64-setup.exe)** | Accesos directos, enlaces `discord://` opcionales y **se actualiza solo** |
| **[⬇️ Portable](https://github.com/PoxiiTV/DiscFast/releases/latest/download/DiscFast-windows-x64-portable.exe)** | Un solo `.exe`: lo abres y listo (sin plugins, que necesitan el instalador) |
| **[🐧 Linux (AppImage)](https://github.com/PoxiiTV/DiscFast/releases/latest/download/DiscFast-linux-x86_64.AppImage)** | Un solo archivo para cualquier distribución (Ubuntu 24.04, Fedora 40 o más nuevas): dale permiso de ejecución y ábrelo. **Se actualiza solo** y se añade al menú de aplicaciones |

Todas las versiones y sus novedades, en **[Releases](../../releases)**.

> 🔐 Inicia sesión con el **código QR** desde el móvil: es lo más seguro y no te cierra la
> sesión de la app del móvil. Tu sesión se guarda en el Administrador de credenciales de Windows.

## ✨ Qué trae

| | |
|---|---|
| ⚡ **Ligero de verdad** | Sin Electron ni navegador. Arranca en décimas de segundo enseñando los mensajes que guardó, y se pone al día mientras lees |
| 🇪🇸 **En castellano** | Toda la interfaz, las fechas, la bandeja del sistema, las notificaciones y el instalador |
| 💎 **NitroFAST** | Usa emojis y stickers de cualquier servidor **sin Nitro**: se envían como enlace a su imagen. Y los que te mandan así se ven como emojis y stickers de verdad. Activado de serie, en **Ajustes → DiscFast+** |
| 🔔 **Sonidos de Discord** | Los sonidos de DiscFast por defecto, o los **originales de Discord** con un botón en **Ajustes → Sonidos** (se descargan de Discord en tu PC) |
| 🌐 **Traductor** | Traduce cualquier mensaje con un clic, y lo que escribes antes de enviarlo. Google gratis, o DeepL con tu clave |
| ✨ **DiscFast+** | Registro de mensajes borrados y editados, partir mensajes largos, galería con Google Lens, visor de permisos, avisos de amigos, dispositivos de cada miembro, modo fantasma y marcar todo como leído |
| 📦 **Archivos grandes** | Los archivos que pasan del límite de Discord, hasta 1 GB, se suben solos a Catbox o Litterbox y el mensaje lleva el enlace, que se ve como la imagen o el vídeo |
| 🛡️ **Detector de estafas** | Los enlaces de phishing conocidos y las imitaciones de Discord o Steam salen en rojo y preguntan antes de abrirse |
| ⏰ **Programar mensajes** | Un reloj en el cuadro de escribir envía el mensaje en 30 minutos, mañana a las 9:00 o el día y la hora que elijas |
| 💾 **Exportar chats** | Clic derecho en un canal o MD: lo guarda entero, desde el primer mensaje, con todos sus archivos, en una página que se ve como el chat |
| 📝 **Transcribir audios** | Pasa a texto los mensajes de voz en tu propio PC, en cualquier idioma, sin enviar nada a ningún sitio |
| 🔊 **Tus sonidos** | Tus propios MP3, OGG o WAV en las llamadas: suenan para todos, en cualquier servidor y sin Nitro |
| 🔒 **Bloqueo con PIN** | Si quieres, DiscFast pide un PIN al abrirse y cada vez que lo sacas de la bandeja. El PIN se guarda cifrado junto a tu sesión, y mientras está bloqueado las notificaciones no enseñan nada. En **Ajustes → DiscFast+** |
| 🤖 **Control remoto de Claude Code** | Maneja las sesiones de Claude Code de tu PC de casa desde cualquier DiscFast, cifrado y con PIN. Mira la guía más abajo |
| 📻 **Radio y Spotify** | Un mini reproductor encima de tu tarjeta: cientos de emisoras españolas (con buscador y favoritas) y los controles de tu Spotify. Se activa en Ajustes → DiscFast+ |
| 🎨 **Temas e iconos** | Hoguera por defecto y 20 temas más (Catppuccin, Dracula, Nord, Gruvbox…). El icono de la app toma el color de cada tema |
| 🎙️ **Voz y vídeo** | Llamadas, cámara y compartir pantalla hasta 4K 60 fps sin Nitro, con supresión de ruido y codificación por la gráfica |
| 🧩 **Plugins y temas** | Tienda con los plugins de Yapfast y los de DiscFast, como **Eliminao** (mensajes temporales), en sandbox y sin acceso a tu cuenta; y tienda de temas |
| 🔄 **Actualizaciones firmadas** | Busca versiones nuevas en este repositorio y solo instala las firmadas con la clave de DiscFast |
| 🛡️ **Sin telemetría** | Nada de analíticas ni informes: tu cuenta solo habla con Discord |

## 🤖 Control remoto de Claude Code

Maneja las sesiones de **Claude Code** de tu ordenador de casa desde cualquier DiscFast:
ves cómo van, les mandas instrucciones, lees lo que responden, creas sesiones nuevas y las
paras. Todo va **cifrado de extremo a extremo** (Discord solo ve texto ilegible) y el panel
pide tu **PIN**. El nombre del panel lo eliges tú.

**En el ordenador de casa** (una sola vez):
1. Instala Claude Code e inicia sesión con tu cuenta.
2. Crea un bot en [discord.com/developers](https://discord.com/developers/applications) → *New Application* → *Bot* → *Reset Token*, y copia el token.
3. En DiscFast: **Ajustes → DiscFast+ → Control remoto → Este ordenador**: pega el token, añade las carpetas en las que puede trabajar y pulsa **Activar**.
4. Pulsa **Invitar el bot** y añádelo a un servidor tuyo (puede ser uno vacío solo para ti).
5. Pulsa **Emparejar un dispositivo**: te sale un **código** que vale **10 minutos** y una sola vez (con 5 códigos erróneos se cierra).

**En el DiscFast desde el que lo quieras controlar:**
1. Pon un PIN en **Ajustes → DiscFast+ → Bloqueo con PIN**.
2. En **Control remoto → Controlar tu ordenador**, escribe el código y pulsa **Emparejar**.
3. Aparece un icono de robot en la lista de servidores: ese es tu panel.

**Qué puedes hacer desde el panel:**
- Escribirle **aunque esté trabajando** (lo lee en la tarea en curso) e **interrumpirle** sin cerrar la sesión.
- **Permitir o denegar** al momento lo que pide, viendo el comando o el cambio exacto, o permitirlo para toda la sesión.
- Ver la conversación **entera**, con cada herramienta desplegable y su resultado, su **lista de tareas**, el contexto usado y los **cambios** de la carpeta (git).
- Cambiar el **modo** (solo leer, preguntar antes, editar, todo) y el **modelo** sobre la marcha, y compactar la conversación.
- Elegir cualquier carpeta de las permitidas, **retomar** una sesión empezada en casa y recibir un **aviso** cuando termina o pide permiso.

**Nunca se pierde nada:** cada sesión es una sesión normal de Claude Code. En casa, `claude --continue`
(o `claude --resume`) sigue justo donde lo dejaste desde fuera, y al revés. Lo que mandes con el PC
apagado se hace cuando vuelve a encenderse (hasta un día después).

**Privado de verdad:** solo se empareja mientras el código está abierto en casa, cada mensaje
cifrado se acepta una sola vez, el PIN del panel tiene las mismas esperas que el bloqueo tras
fallar, y **Revocar acceso** en casa echa al dispositivo emparejado al instante. Permitir
**siempre** o pasar al modo **Todo** pide confirmación.

> El agente no abre puertos: solo se conecta a Discord. Apagado no consume nada. Cada
> persona necesita su propia cuenta de Claude Code.

## ⚠️ Antes de usarlo

Discord no permite clientes de terceros en sus Términos de Servicio. Usar DiscFast, como
cualquier cliente alternativo, tiene un riesgo (bajo) de sanción de la cuenta. Si te
preocupa, pruébalo primero con una cuenta secundaria.

## 🔧 Compilar

Requiere [Rust](https://rustup.rs), Visual Studio Build Tools (C++), LLVM, NASM e
[Inno Setup 6](https://jrsoftware.org/isinfo.php) para el instalador.

```bat
start.bat     :: abre DiscFast en modo desarrollo
build.bat     :: genera el portable y el instalador en dist\
release.bat   :: firma y publica la versión de Cargo.toml en GitHub
```

Para publicar: sube la versión en `Cargo.toml`, escribe su sección en `CHANGELOG.md` y
ejecuta `publish.bat` y después `release.bat`. La versión de Linux se compila sola en
GitHub Actions mientras se compila la de Windows en tu PC; luego las dos se firman aquí con
`%USERPROFILE%\.discfast\minisign.key`: guárdala a salvo, sin ella las copias instaladas no
aceptan versiones nuevas. La clave nunca sale de tu PC.

### 🗃️ Estructura

```
crates/yapfast-iced/      la ventana: pantallas, ajustes, selector de emojis…
crates/yapfast-core/      la lógica: mensajes, NitroFAST, sonidos, temas
crates/yapfast-discord/   la conexión con Discord
assets/i18n/es.json       los textos en castellano (inglés → castellano)
vendor/                   librerías con parches propios (iced, cosmic-text…)
scripts/discfast-*        icono, renombrado, traducciones
docs/discfast-sync-bot.md cómo traer versiones nuevas del proyecto original
```

### 🌍 Traducciones

Si ves algún texto en inglés, falta en `assets/i18n/es.json`. Este comando lista los
que faltan:

```bat
python scripts\discfast-i18n.py missing
```

---

## 🇬🇧 English

**DiscFast** is a native Discord client for Windows and Linux, written in Rust: no browser inside,
about **30 MB of RAM** against ~700 MB for the official app, and a Spanish interface.

- **NitroFAST** built in: use any server's emoji and stickers without Nitro (sent as a
  link to their picture), and see such links as real emoji and stickers.
- **DiscFast+**: a message translator (Google, or DeepL with your key), long messages split
  automatically, a message logger (deleted and edited messages), a channel-wide image gallery
  with Google Lens, a permissions viewer, friend alerts, device marks, ghost typing and mark
  everything as read.
- **More DiscFast+** (all off until turned on): big files over Discord's limit sent as a link
  through Catbox or Litterbox, a scam link guard, scheduled messages, whole chats exported with
  their files, voice messages transcribed on your own computer (Whisper), and your own sounds
  played into calls for everyone, without Nitro.
- **PIN lock**: optionally asks for a PIN when it opens and each time it comes back
  from the tray (the PIN is only stored hashed).
- **Radio and Spotify**: a mini player above your card with hundreds of Spanish radio stations
  (search and favourites) and controls for your Spotify (Premium needed to control it).
- **Claude Code remote control**: drive the Claude Code sessions on your home computer from any
  DiscFast, end-to-end encrypted through a Discord bot of your own, behind your PIN. Write to it
  while it works, answer its permission requests, interrupt it, switch mode and model, see the whole
  conversation, its tasks and its git changes; `claude --continue` at home goes on from there.
  Pairing only opens for 10 minutes when you ask for it at home, each message is accepted once, and
  **Revoke access** cuts the paired device off at once.
- **Discord's original sounds** with one button, downloaded from Discord on your PC.
- **Themes** with an app icon in each theme's colour, signed **auto-updates** from this
  repository, sandboxed **plugins**, and **no telemetry**.
- Download the latest [installer](https://github.com/PoxiiTV/DiscFast/releases/latest/download/DiscFast-windows-x64-setup.exe)
  or [single-file portable](https://github.com/PoxiiTV/DiscFast/releases/latest/download/DiscFast-windows-x64-portable.exe),
  or the [Linux AppImage](https://github.com/PoxiiTV/DiscFast/releases/latest/download/DiscFast-linux-x86_64.AppImage)
  (self-updating). Build with `build.bat`; publish with `release.bat`, which builds Linux on GitHub Actions.

Discord's Terms don't allow third-party clients: using one carries a (low) risk of
account action.

<br />

<div align="center">
<sub>
DiscFast parte de <a href="https://github.com/yapfast/yapfast">Yapfast</a>, de sus desarrolladores, bajo la licencia GPL-3.0; su README original está en <a href="UPSTREAM-README.md">UPSTREAM-README.md</a>.<br />
DiscFast is based on <a href="https://github.com/yapfast/yapfast">Yapfast</a> by its developers, under the GPL-3.0.
</sub>
</div>

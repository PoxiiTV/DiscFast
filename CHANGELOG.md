# Changelog

## v0.8.2

### 🇪🇸 Español
- **Seis funciones nuevas en DiscFast+**, todas desactivadas hasta que las enciendas (apagadas no gastan nada):
  - **Archivos grandes**: lo que pasa del límite de Discord, hasta 1 GB, se sube solo a **Catbox** (para siempre, hasta 200 MB) o **Litterbox** (3 días, hasta 1 GB) y el mensaje lleva el enlace, que se ve como la imagen o el vídeo.
  - **Detector de estafas**: los enlaces de phishing conocidos (lista de Sinking Yachts, actualizada a diario) y las imitaciones de Discord o Steam salen **en rojo** y preguntan antes de abrirse.
  - **Programar mensajes**: un reloj en el cuadro de escribir lo envía en 30 minutos, 1 o 3 horas, mañana a las 9:00 o el día y la hora que elijas. DiscFast tiene que estar abierto (en la bandeja vale).
  - **Exportar chats**: clic derecho en un canal o MD y se guarda **entero**, desde el primer mensaje, con adjuntos, avatares y emojis descargados, en `Documentos/DiscFast`: una página que se ve como el chat y un JSON.
  - **Transcribir mensajes de voz** en tu propio PC con Whisper, en cualquier idioma y sin enviar nada fuera. La primera vez descarga el modelo (190 MB); después tarda unos 5 segundos por mensaje.
  - **Tus sonidos en llamadas**: los MP3, OGG o WAV de `Documentos/DiscFast/Sonidos` salen arriba del soundboard y suenan **para todos**, en cualquier servidor y sin Nitro, aunque estés callado.
- **Arreglado**: los stickers de otros servidores con NitroFAST daban «no tienes permiso»; ahora van como enlace.

### 🇬🇧 English
- **Six new DiscFast+ features**, all off until you turn them on (off, they cost nothing):
  - **Big files**: anything over Discord's limit, up to 1 GB, goes to **Catbox** (for good, up to 200 MB) or **Litterbox** (3 days, up to 1 GB) and the message carries the link, which shows as the picture or video.
  - **Scam guard**: known phishing links (Sinking Yachts' list, updated daily) and fakes of Discord or Steam show **in red** and ask before opening.
  - **Scheduled messages**: a clock in the composer sends it in 30 minutes, 1 or 3 hours, tomorrow at 9:00 or on the day and time you choose. DiscFast must be open (the tray is enough).
  - **Export chats**: right-click a channel or DM to save it **whole**, from its first message, with attachments, avatars and emoji downloaded, in `Documents/DiscFast`: a page that looks like the chat and a JSON file.
  - **Transcribe voice messages** on your own computer with Whisper, in any language, sending nothing anywhere. The first time it downloads the model (190 MB); then it takes about 5 seconds a message.
  - **Your sounds in calls**: the MP3, OGG or WAV files in `Documents/DiscFast/Sonidos` head the soundboard and play **for everyone**, in any server, without Nitro, even while you're quiet.
- **Fixed**: other servers' stickers with NitroFAST said "you don't have permission"; they now go as a link.

## v0.8.1

### 🇪🇸 Español
- **Control remoto más privado**: nadie más puede hacerse con el acceso a tu PC.
  - **Emparejar solo cuando tú quieras**: en casa pulsa **Emparejar un dispositivo** y el código vale **10 minutos** y una sola vez; con 5 códigos erróneos se cierra.
  - **Revocar acceso**: un botón en casa echa al dispositivo emparejado al instante y cierra sus sesiones.
  - **El PIN del panel** comparte las esperas del bloqueo: tras varios fallos hay que esperar, cada vez más.
  - **Sin reenvíos**: cada mensaje cifrado se acepta una sola vez, así que copiar uno viejo no sirve de nada.
  - **Confirmación** antes de permitir algo **siempre** en una sesión y antes de pasar al modo **Todo**.

### 🇬🇧 English
- **More private remote control**: nobody else can take over access to your PC.
  - **Pair only when you want**: at home press **Pair a device** and the code works for **10 minutes**, once; 5 wrong codes close it.
  - **Revoke access**: a button at home cuts the paired device off at once and closes its sessions.
  - **The panel's PIN** shares the lock's waits: after a few wrong tries you have to wait, longer each time.
  - **No replays**: each encrypted message is accepted only once, so copying an old one does nothing.
  - **Confirmation** before allowing something **always** in a session and before switching to **Everything** mode.

## v0.8.0

### 🇪🇸 Español
- **Control remoto 2.0**: control total de Claude Code desde DiscFast.
  - **Sesiones vivas**: escríbele aunque esté trabajando (lo lee en la tarea en curso) e **interrúmpele** sin cerrar la sesión.
  - **Permisos al momento**: cuando pide algo ves el comando o el cambio exacto y eliges **Permitir**, **Siempre en esta sesión** o **Denegar**.
  - **Historial completo**: al abrir o retomar una sesión ves toda la conversación; cada herramienta se despliega con su resultado.
  - **Su lista de tareas**, el **contexto** usado, los **cambios** de la carpeta (git) y botón para **compactar**.
  - **Modo y modelo** cambiables sobre la marcha: solo leer, preguntar antes, editar o todo; automático, Opus, Sonnet o Haiku.
  - **Avisos** cuando una sesión termina, falla o pide permiso.
  - **Nunca se pierde nada**: en casa `claude --continue` sigue justo donde lo dejaste desde fuera, y lo que mandes con el PC apagado se hace al volver.
  - Más rápido: los mensajes van comprimidos y Claude Code se cierra solo tras 20 minutos sin uso para liberar memoria.
  - El agente del PC de casa se pone al día solo: al abrir DiscFast actualizado, sustituye al antiguo.

### 🇬🇧 English
- **Remote control 2.0**: full control of Claude Code from DiscFast.
  - **Live sessions**: write to it while it works (it reads it in the task at hand) and **interrupt** it without closing the session.
  - **Permissions on the spot**: when it asks for something you see the exact command or change and pick **Allow**, **Always in this session** or **Refuse**.
  - **Whole history**: opening or taking up a session shows the whole conversation; each tool unfolds with its result.
  - **Its task list**, the **context** used, the folder's **changes** (git) and a **compact** button.
  - **Mode and model** switchable on the fly: read only, ask first, edit or everything; auto, Opus, Sonnet or Haiku.
  - **Notifications** when a session finishes, fails or asks for permission.
  - **Nothing is ever lost**: at home `claude --continue` goes on right where you left it, and what you send while the PC is off is done when it's back.
  - Faster: messages go compressed, and Claude Code closes itself after 20 idle minutes to free memory.
  - The home PC's agent updates itself: opening the updated DiscFast replaces the old one.

## v0.7.1

### 🇪🇸 Español
- **Radio y Spotify** ahora viene **desactivado por defecto**: actívalo en **Ajustes → DiscFast+ → Radio y Spotify**.

### 🇬🇧 English
- **Radio and Spotify** now comes **off by default**: turn it on in **Settings → DiscFast+ → Radio and Spotify**.

## v0.7.0

### 🇪🇸 Español
- **Radio y Spotify**: un mini reproductor encima de tu tarjeta, que se pliega en una sola línea.
  - **Radio**: cientos de emisoras españolas ordenadas por las más escuchadas (Cadena 100, LOS40, COPE, SER, Rock FM, Cadena Dial, Kiss FM, RAC1…), con buscador, ⭐ favoritas, volumen y el título de lo que suena cuando la emisora lo envía.
  - **Spotify**: la canción que suena, reproducir/pausa, anterior/siguiente, aleatorio, repetir, barra de tiempo y volumen. Controlarlo necesita Spotify vinculado en Conexiones y Premium.
  - Viene desactivado: actívalo en **Ajustes → DiscFast+**. No gasta nada mientras no lo usas.
- **Control remoto**:
  - **Elige la carpeta que quieras**: un explorador con la ruta arriba para moverte por las carpetas permitidas.
  - **Retomar de casa**: sigue desde fuera una sesión de Claude Code que empezaste en el PC.
  - **Continuar en casa**: copia `claude --resume` para seguir en una terminal una sesión del panel.

### 🇬🇧 English
- **Radio and Spotify**: a mini player above your card that folds into a single line.
  - **Radio**: hundreds of Spanish stations, most listened first (Cadena 100, LOS40, COPE, SER, Rock FM, Cadena Dial, Kiss FM, RAC1…), with search, ⭐ favourites, volume and what's playing when the station sends it.
  - **Spotify**: the song playing, play/pause, previous/next, shuffle, repeat, a time bar and volume. Controlling it needs Spotify linked in Connections and Premium.
  - It comes off: turn it on in **Settings → DiscFast+**. It costs nothing while unused.
- **Remote control**:
  - **Pick any folder**: a browser with a path bar to move through the allowed folders.
  - **Take up one from home**: carry on from anywhere a Claude Code session you started on the computer.
  - **Continue at home**: copies `claude --resume` to carry on a panel session in a terminal.

## v0.6.0

### 🇪🇸 Español
- **Control remoto de Claude Code**: maneja las sesiones de Claude Code de tu ordenador de casa desde cualquier DiscFast.
  - Ves cada sesión y su estado, le mandas instrucciones, lees sus respuestas en directo, creas sesiones nuevas en las carpetas que permitas y las paras.
  - Tres modos por sesión: solo leer, editar archivos o todo. Si Claude se queda sin permiso para algo, un botón lo permite y continúa.
  - **Cifrado de extremo a extremo** con un código de emparejamiento: Discord solo transporta texto ilegible. El panel pide tu **PIN** y su nombre lo eliges tú.
  - En casa funciona el agente de DiscFast con un bot de Discord tuyo: no abre puertos y apagado no consume nada. Se configura en **Ajustes → DiscFast+ → Control remoto** (guía en el README).

### 🇬🇧 English
- **Claude Code remote control**: drive the Claude Code sessions on your home computer from any DiscFast.
  - See each session and its state, send it instructions, read its answers live, start new sessions in the folders you allow and stop them.
  - Three modes per session: read only, edit files or everything. When Claude is refused something, one button allows it and carries on.
  - **End-to-end encrypted** with a pairing code: Discord only carries unreadable text. The panel asks for your **PIN**, and you name it.
  - At home, DiscFast's agent runs with a Discord bot of yours: no open ports, and nothing used while it's off. Set it up in **Settings → DiscFast+ → Remote control** (guide in the README).

## v0.5.9

### 🇪🇸 Español
- **Registro de mensajes** (activado de serie): los mensajes que alguien borra se quedan en pantalla, en rojo, y los editados enseñan debajo lo que decían antes, tachado. Todo se queda en tu ordenador.
- **Avisos de amigos** (desactivado de serie): una notificación cuando un amigo se conecta o empieza a jugar a algo.
- **Botón de juego** (desactivado de serie): un botón 🎮 junto al micro que oculta o muestra a qué juegas, con un clic.
- **Mostrar dispositivos** (desactivado de serie): iconos junto al nombre de cada miembro que dicen si está en el ordenador, el móvil, la web o la consola, del color de su estado.
- **El traductor viene en español de serie** para lo que escribes.
- «(editado)» ya sale en castellano.
- Todo se activa en **Ajustes → DiscFast+ → Extras**.

### 🇬🇧 English
- **Message logger** (on by default): messages someone deletes stay on screen, in red, and edited ones show what they said before underneath, struck through. It all stays on your computer.
- **Friend alerts** (off by default): a notification when a friend comes online or starts playing something.
- **Game button** (off by default): a 🎮 button by the mic that hides or shows the game you play, with one click.
- **Show devices** (off by default): marks by each member's name saying whether they're on a computer, phone, the web or a console, in their status colour.
- **The translator defaults to Spanish** for what you write.
- "(edited)" now shows in Spanish.
- Everything is in **Settings → DiscFast+ → Extras**.

## v0.5.8

### 🇪🇸 Español
- **Nueva sección DiscFast+** en Ajustes: NitroFAST, el traductor, los extras y el bloqueo con PIN, todo junto.
- **Traductor de mensajes**:
  - «Traducir» en el clic derecho de cada mensaje (y en su menú ⋯); la traducción sale debajo, con «Ver original».
  - Botón 🌐 en el cuadro de escribir para traducir lo que escribes al idioma que elijas antes de enviarlo.
  - Usa el traductor de Google (o MyMemory si Google no responde), o DeepL si pones tu clave, que se guarda junto a tu sesión.
- **Partir mensajes largos**: si te pasas del límite de Discord, se envía en varios mensajes (hasta 5), cortados entre párrafos o frases y uno detrás de otro.
- **Galería de imágenes**: con ← → el visor pasa por todas las imágenes del canal, no solo las del mismo mensaje, y tiene botón para **buscar la imagen con Google Lens**.
- **Visor de permisos**: clic derecho sobre alguien en un servidor → «Ver permisos», y ves qué puede hacer en ese canal.
- **Modo fantasma**: escribe sin que los demás vean «está escribiendo…».
- **Botón para marcar todo como leído** bajo la lista de servidores; aparece solo cuando hay algo sin leer.
- **El bloqueo con PIN, más seguro**:
  - Mientras está bloqueado, las notificaciones solo dicen «Nuevo mensaje», sin quién ni qué.
  - El PIN se guarda cifrado junto a tu sesión de Discord (Administrador de credenciales de Windows o el llavero de Linux), no en un archivo de ajustes. Los PIN de versiones anteriores se mueven solos.
  - Los fallos se recuerdan aunque cierres DiscFast, y la espera crece: 30 segundos, luego 5 minutos y luego media hora, con cuenta atrás.

### 🇬🇧 English
- **New DiscFast+ section** in Settings: NitroFAST, the translator, the extras and the PIN lock, all together.
- **Message translator**:
  - "Translate" in each message's right-click menu (and its ⋯ menu); the translation shows underneath, with "Show original".
  - A 🌐 button in the message box translates what you write into the language you choose, before you send it.
  - It uses Google's translator (or MyMemory if Google won't answer), or DeepL with your key, kept with your session.
- **Split long messages**: past Discord's limit, it goes as several messages (up to 5), cut between paragraphs or sentences, one after another.
- **Image gallery**: ← → in the viewer goes through every picture in the channel, not just the message's, and a button **searches the picture with Google Lens**.
- **Permissions viewer**: right-click someone in a server → "View permissions" to see what they can do in that channel.
- **Ghost mode**: type without others seeing "typing...".
- **Mark everything as read button** under the server list; it shows only while something is unread.
- **A safer PIN lock**:
  - While locked, notifications only say "New message", without who or what.
  - The PIN is stored hashed next to your Discord session (Windows Credential Manager or the Linux keyring), not in a settings file. PINs from earlier versions move by themselves.
  - Wrong tries are remembered even if you close DiscFast, and the wait grows: 30 seconds, then 5 minutes, then half an hour, with a countdown.

## v0.5.7

### 🇪🇸 Español
- **DiscFast para Linux**: un único archivo AppImage para cualquier distribución (Ubuntu 24.04, Fedora 40 o más nuevas). Dale permiso de ejecución y ábrelo; se añade solo al menú de aplicaciones.
- **También se actualiza solo en Linux**, con la misma firma que la versión de Windows.
- Enlace fijo de descarga: `DiscFast-linux-x86_64.AppImage`.

### 🇬🇧 English
- **DiscFast for Linux**: a single AppImage file for any distribution (Ubuntu 24.04, Fedora 40 or newer). Make it executable and open it; it adds itself to the app menu.
- **It updates itself on Linux too**, with the same signature as the Windows version.
- Fixed download link: `DiscFast-linux-x86_64.AppImage`.

## v0.5.6

### 🇪🇸 Español
- **Nueva pantalla de bloqueo**, más limpia: el logo, el nombre y un punto por cada número que escribes.
- **Se desbloquea sola** en cuanto escribes el PIN correcto, sin pulsar Intro. Si te equivocas, los puntos se ponen en rojo y se borran.
- Haz clic donde quieras de la pantalla y sigue escribiendo: el PIN no necesita un campo seleccionado.

### 🇬🇧 English
- **New lock screen**, cleaner: the logo, the name and a dot for each digit you type.
- **Unlocks by itself** as soon as you type the right PIN, no Enter needed. A wrong one turns the dots red and clears them.
- Click anywhere on the screen and keep typing: the PIN doesn't need a field to be selected.

## v0.5.5

### 🇪🇸 Español
- **Bloqueo con PIN**: en Ajustes → Ventana puedes poner un PIN de 4 a 8 números. DiscFast lo pide al abrirse y cada vez que lo abres desde la bandeja, hasta que lo escribas bien.
- **El PIN no se guarda tal cual**: solo se guarda cifrado (con SHA-256, sal y 100.000 vueltas). Tras 5 fallos seguidos hay que esperar 30 segundos.
- Para **cambiarlo o quitarlo** se pide el PIN actual.

### 🇬🇧 English
- **PIN lock**: in Settings → Window you can set a PIN of 4 to 8 digits. DiscFast asks for it when it opens and each time you open it from the tray, until it's typed right.
- **The PIN isn't stored as typed**: only a hash is kept (SHA-256, salted, 100,000 rounds). After 5 wrong tries in a row you have to wait 30 seconds.
- **Changing or removing it** asks for the current PIN.

## v0.5.4

### 🇪🇸 Español
- **Tienda de plugins propia**: Ajustes → Plugins lee el catálogo de DiscFast, con todos los plugins de Yapfast (se sincroniza cada día) y los de DiscFast.
- **Eliminao**, el primer plugin de DiscFast: mensajes temporales que se borran solos cuando pasa el tiempo que eliges. Instálalo desde la tienda si lo quieres.

### 🇬🇧 English
- **Its own plugin store**: Settings → Plugins reads DiscFast's catalog, with every Yapfast plugin (synced daily) and DiscFast's own.
- **Eliminao**, DiscFast's first plugin: temporary messages that delete themselves after the time you choose. Install it from the store if you want it.

## v0.5.3

### 🇪🇸 Español
- **Se actualiza sola**: cuando sale una versión nueva, DiscFast la instala y se reinicia (nunca en mitad de una llamada). Se puede desactivar en Ajustes → Acerca de.
- **Los mensajes ya no se traducen**: lo que escribe la gente se veía a veces cambiado (por ejemplo, «no se» salía como «sin se»). Solo se traduce la interfaz.
- **Pantalla completa de los directos arreglada**: con la ventana maximizada se quedaba la barra de tareas y bandas negras a los lados.
- **Enlaces de descarga fijos**: `DiscFast-windows-x64-setup.exe` y `DiscFast-windows-x64-portable.exe` en cada versión.
- **NitroFAST tiene su propia sección** en Ajustes, con icono de gema: qué hace y su interruptor, a la vista.
- **Explicaciones más cortas** en los ajustes de NitroFAST y Sonidos de Discord; el detalle, en el botón ⓘ.
- **Traducción más fina**: los textos de la interfaz se traducen de forma coherente en todos los componentes.

### 🇬🇧 English
- **Updates itself**: when a new version is out, DiscFast installs it and restarts (never in the middle of a call). It can be turned off in Settings → About.
- **Messages are no longer translated**: what people write sometimes showed changed (for example, "no se" showed as "sin se"). Only the interface is translated.
- **Stream full screen fixed**: with the window maximized, the taskbar stayed and black bars showed at the sides.
- **Fixed download links**: `DiscFast-windows-x64-setup.exe` and `DiscFast-windows-x64-portable.exe` in every version.
- **NitroFAST has its own section** in Settings, with a gem icon: what it does and its switch, in plain sight.
- **Shorter explanations** for the NitroFAST and Discord sounds settings; the details are behind the ⓘ button.
- **Finer translation**: interface text is translated the same way across every component.

## v0.5.1

### 🇪🇸 Español
- **Primera versión de DiscFast**, basada en [Yapfast](https://github.com/yapfast/yapfast) 0.5.1.
- **Interfaz en castellano** desde el primer arranque.
- **Nuevo nombre e icono** de la familia Poxi.
- **Actualizaciones automáticas** desde este repositorio, firmadas con la clave de DiscFast.
- **NitroFAST** de serie: emojis y stickers de cualquier servidor sin Nitro, enviados como enlace, y los que te mandan así se ven como emojis y stickers.
- **Sonidos originales de Discord** con un botón en Ajustes → Sonidos.
- **Hoguera** como tema por defecto y **un icono por tema**, con el color de cada uno.

### 🇬🇧 English
- **First DiscFast release**, based on [Yapfast](https://github.com/yapfast/yapfast) 0.5.1.
- **Spanish interface** from the first run.
- **New name and icon** from the Poxi family.
- **Automatic updates** from this repository, signed with DiscFast's key.
- **NitroFAST** built in: any server's emoji and stickers without Nitro, sent as links, and links like these shown as emoji and stickers.
- **Discord's original sounds** with one button in Settings → Sounds.
- **Bonfire** as the default theme and **an icon per theme**, in each one's colour.

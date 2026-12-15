# Sincronizador: traer las versiones de Yapfast a DiscFast

DiscFast (`F:\Disscord2`, rama `discfast`) es un fork privado de
[Yapfast](https://github.com/yapfast/yapfast) con marca, icono, interfaz en
castellano y actualizaciones propias. El sincronizador trae cada versión
estable de Yapfast, vuelve a aplicar lo de DiscFast, traduce lo nuevo,
compila, firma y publica **solo**, sin botón de confirmación. Las copias
instaladas se actualizan solas desde las releases de `PoxiiTV/DiscFast`.

Si algo falla (conflicto, test, build, smoke test, traducción, peso), **no
publica** y avisa con el motivo.

## Reparto

El trabajo se parte en dos máquinas porque el PC Windows no está siempre
encendido y la clave de firma no puede salir de él.

| Dónde | Qué | Cuándo |
|---|---|---|
| **Mini PC** (LXC 102, `ssh minipc-djhrx3`) | Mira Yapfast, hace el merge, el rebrand y cuenta los textos nuevos. Deja el resultado en la rama `sync/vX.Y.Z` | Todos los días a las 05:45 UTC (06:45 en invierno, 07:45 en verano), cron de root |
| **PC Windows** | Recoge la rama, traduce con Claude, pone versión y changelog, pasa los tests, compila, firma, publica y avisa | Tarea programada «DiscFast - Sincronizar con Yapfast»: 5 min después de iniciar sesión y cada 2 horas |

Si el PC está apagado, la rama espera en el mini PC el tiempo que haga falta.
Cuando se enciende, la tarea la recoge. Si se apaga a mitad, la siguiente
vuelta sigue desde el último paso guardado.

### El repo del mini PC

El historial de Yapfast tiene commits de otros autores y **no se sube a
GitHub** (`publish.bat` sube solo una «foto»). Por eso el mini PC tiene su
propio repo, al que el PC llega por SSH (sin abrir nada al exterior):

```
/opt/discfast-sync/
  sync.py          copia de scripts/discfast-sync-minipc.py
  discfast.git     repo «hub» (bare): ramas discfast y sync/vX.Y.Z
  trabajo/         clon de trabajo (remotos hub y upstream = github yapfast)
  estado/          ultima.json (última vuelta) y vX.Y.Z.json (resultado de cada versión)
/var/log/discfast-sync.log
```

En el PC es el remoto `minipc` (`ssh://minipc-djhrx3/opt/discfast-sync/discfast.git`,
sin etiquetas: las de Yapfast chocan con las de DiscFast, p. ej. `v0.5.1`).
El PC le sube su rama `discfast` en cada vuelta (solo avance rápido, nunca
forzado), así el mini PC fusiona sobre lo último.

Para actualizar el script del mini PC tras cambiarlo:
`scp scripts/discfast-sync-minipc.py minipc-djhrx3:/opt/discfast-sync/sync.py`.

### Los avisos

Llegan por el chat de Telegram de Manolo (la central de PoxiBRAIN): el PC
llama a `avisar()` de `agentes/lib.mjs` con el `.env` de la central. No hay
bot ni token propios.

El mini PC no habla con Telegram (el token no sale del PC y la central solo
escucha en local): deja su resultado en `estado/` y el PC lo lee por SSH y
avisa. Por eso el aviso de «versión detectada» llega cuando el PC se
enciende, junto con «preparada».

| Aviso | Cuándo |
|---|---|
| 🆕 Yapfast vX.Y.Z detectada y preparada (textos nuevos, cambios) | Al recogerla |
| ✅ DiscFast vX.Y.Z publicada, con el enlace | Al terminar |
| ⚠️ Conflicto, con la lista de archivos | El mini PC no pudo fusionar |
| ❌ No se publica, con el motivo y las últimas líneas del log | Falla un paso |
| ⏸️ El repo tiene cambios sin guardar | Hay versión lista pero `F:\Disscord2` no está limpio en `discfast` |
| ⚠️ Mini PC sin contestar 24 h, o sin mirar Yapfast 3 días | Algo se ha parado |

Cada aviso sale una sola vez (`avisados` en el estado del PC).

## Qué versiones seguir

Solo las **releases estables** de Yapfast: etiquetas `vX.Y.Z` sin guion. Se
ignoran las nightlies (`v0.6.0-nightly.…`) y los commits sueltos de `main`.

El mini PC toma la estable más alta y la prepara si no está ya dentro de
`discfast` (`git merge-base --is-ancestor`). Si hay varias ramas `sync/*`
pendientes, el PC publica la más nueva y borra las que ya contiene.

**Versión de DiscFast**: la de Yapfast si es mayor que la actual; si no, el
siguiente parche de la actual (DiscFast ya va por delante: 0.5.3 frente a la
0.5.1 de Yapfast). No se usa `X.Y.Z-1`: para el actualizador es una
pre-release, más vieja que `X.Y.Z`, y las copias no se actualizarían.

## Flujo

### En el mini PC (`scripts/discfast-sync-minipc.py`)

1. `git fetch hub` y `git fetch --tags upstream`.
2. Si la última estable ya está en `discfast`, o ya tiene rama `sync/`, o ya
   chocó con esta misma base: no hace nada.
3. Cuenta los textos sin traducir de la base (los que DiscFast ya deja en inglés).
4. `git checkout -B sync/vX.Y.Z hub/discfast` y
   `git merge --no-ff -m "chore: fusiona Yapfast vX.Y.Z" vX.Y.Z`.
   - Conflictos que se resuelven solos (la regla está en «Lo que es de
     DiscFast»): `.github/` y `AGENTS.md` fuera; iconos, `discfast.iss` y
     `yapfast.rc`, los nuestros.
   - Cualquier otro: `git merge --abort`, guarda la lista en
     `estado/vX.Y.Z.json` y para. El PC avisa. No se inventa ninguna resolución.
5. `python3 scripts/discfast-rebrand.py` y commit
   `chore: marca DiscFast en Yapfast vX.Y.Z`.
6. Cuenta los textos nuevos sin traducir y sube `sync/vX.Y.Z` al hub.

`python3 /opt/discfast-sync/sync.py --seco` hace todo menos subir y guardar.
Con `--seco --ref <referencia>` se prueba contra cualquier commit (p. ej.
`upstream/main`).

### En el PC (`scripts/discfast-sync.py`)

Estado en `%USERPROFILE%\.discfast\sync\estado.json`; logs (uno por día y uno
por paso) en `%USERPROFILE%\.discfast\sync\logs\`.

1. Lee el estado del mini PC, avisa de conflictos o errores y hace
   `git fetch minipc`.
2. Para empezar, `F:\Disscord2` tiene que estar en `discfast` y sin cambios
   (`git status --porcelain` vacío). Si no, avisa y lo intenta en la vuelta
   siguiente.
3. **Rama**: `git switch -C sync/vX.Y.Z minipc/sync/vX.Y.Z`. Si `discfast`
   tiene commits que el mini PC no vio, los fusiona; si chocan, aborta y avisa.
4. **Castellano**: `discfast-i18n.py missing 1`, menos los que ya faltaban en
   `discfast`. Claude (`claude -p`, modelo `sonnet`, sin herramientas ni
   ajustes de usuario, salida JSON con esquema) los traduce en lotes de 120
   con las reglas de abajo y una tabla de referencia sacada de `es.json`.
   `discfast-i18n.py merge` descarta las que no cuadran de huecos y se
   reintentan una vez.
5. **Versión** en `Cargo.toml` y `cargo update -w`.
6. **Changelog**: sección `## vX.Y.Z` bilingüe (`### 🇪🇸 Español` /
   `### 🇬🇧 English`). La primera viñeta enlaza la release de Yapfast; el resto
   lo resume Claude de `gh release view vX.Y.Z --repo yapfast/yapfast`, solo
   lo que se nota en Windows. Respeta los `\r\n` del archivo.
7. **Commit** `chore: sincroniza con Yapfast vX.Y.Z`, con el autor de git del
   PC (Poxi), sin co-autores.
8. **Comprobar**, en orden; si algo falla, no publica:
   ```bat
   cmd /c "scripts\discfast-env.bat && cargo test --locked --profile fast -p yapfast-iced-kit i18n"
   cmd /c "scripts\discfast-env.bat && cargo test --locked --profile fast --bin discfast update::"
   cmd /c ".\build.bat < nul"
   dist\DiscFast-windows-x64-portable.exe --smoke-test   (debe decir «build check passed»)
   ```
   - El build no puede dejar cambios en archivos del repo.
   - **Peso**: si el portable crece más de un 50 % respecto a la última
     release, no publica; más de un 20 %, publica y lo marca con ⚠️.
9. **Publicar**: `git switch discfast`, `git merge --ff-only sync/vX.Y.Z`,
   `.\publish.bat "chore: sincroniza con Yapfast vX.Y.Z"` y `.\release.bat`
   (firma con `%USERPROFILE%\.discfast\minisign.key`, que no sale del PC).
   Si `discfast` cambió durante el build, no publica y lo repite en la vuelta
   siguiente.
10. **Recoger**: borra `sync/vX.Y.Z` (local y del hub), sube `discfast` al hub
    y avisa con el enlace.

Reintentos: un fallo en los pasos 3-8 se reintenta en la vuelta siguiente. Al
segundo fallo con el mismo código, para y lo dice; se fuerza con
`python scripts\discfast-sync.py --reintentar`. Si una vuelta se corta a
mitad de la traducción, lo que quedó a medias va a un `git stash`
(«discfast-sync vX.Y.Z …»), no se tira.

`git push` de la rama `discfast` a GitHub: **nunca** (llevaría el historial de
Yapfast). Lo único que sube a GitHub es la foto de `publish.bat`.

### Comandos

| Comando (en `F:\Disscord2`) | Hace |
|---|---|
| `python scripts\discfast-sync.py` | Una vuelta, como la tarea programada |
| `python scripts\discfast-sync.py --seco` | Dice qué haría; no cambia ni manda nada |
| `python scripts\discfast-sync.py --ensayo` | Todo el flujo del PC en una rama de usar y tirar (`ensayo/sync`) con un texto nuevo falso: traduce, versión, changelog, tests, build, smoke test y peso. **No publica.** Avisa con el resultado. Deja `dist\` con ese build |
| `python scripts\discfast-sync.py --reintentar` | Vuelve a intentar una versión que falló dos veces |
| `python scripts\discfast-sync.py --aviso "texto"` | Manda un aviso de prueba |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\discfast-sync-tarea.ps1` | Crea o actualiza la tarea programada |
| `ssh minipc-djhrx3 python3 /opt/discfast-sync/sync.py --seco` | Vuelta en seco del mini PC |

## Reglas para traducir textos nuevos (paso 4)

Van tal cual en el prompt de Claude (`REGLAS` en `scripts/discfast-sync.py`):

- Castellano de España, de tú, frases cortas para botones y etiquetas. La
  tabla `assets\i18n\es.json` es la referencia de estilo y vocabulario: usa
  los mismos términos que ya hay («Ajustes», «Silenciar», «Mensajes directos»,
  «Servidor», «Canal»…).
- `{}` es un hueco que el programa rellena: deja el mismo número. Si el orden
  cambia en castellano, usa `{0}`, `{1}`… (posición del hueco en inglés), y no
  mezcles los dos estilos en un mismo texto.
- Conserva espacios iniciales y finales, puntuación, `…`, saltos de línea,
  emojis, comillas invertidas y nombres de marca (DiscFast, Discord, Nitro…).
- Si un texto no es para personas (identificador, ruta, nombre de archivo,
  clave JSON, variable de entorno, mensaje solo para desarrolladores), la
  traducción es `""` y se queda como está.

## Lo que es de DiscFast (y hay que conservar)

Si el merge choca, el conflicto casi siempre está aquí. **Nunca** se resuelve
dejando la versión de Yapfast en estas partes:

| Qué | Dónde |
|---|---|
| Nombre visible DiscFast | Textos de los `.rs`, que aplica `scripts\discfast-rebrand.py`. Las líneas con `// keep: upstream name` no se tocan |
| Ejecutable `discfast.exe` | `Cargo.toml`, sección `[[bin]]` y `default-run` |
| Datos en `%LOCALAPPDATA%\poxi\DiscFast` | `crates\yapfast-core\src\lib.rs` (`ProjectDirs::from`) |
| Protocolo `discfast://` | `src\protocol.rs`, `src\main.rs` |
| Actualizaciones desde `PoxiiTV/DiscFast` | `src\update.rs` (`RELEASES`, `PAGES`) |
| Clave de firma propia | `src\update\signature.rs` (`KEYS`), `packaging\keys\stable.pub`. Las claves de Yapfast no vuelven |
| Firmas de los tests del actualizador | `src\update\testdata\installer.minisig` y `mismatched.minisig`, firmadas con la clave de test para `DiscFast-0.4.1-windows-x64-setup.exe` (`testdata\sign`) |
| Actualizaciones activadas por defecto | `crates\yapfast-iced\src\layout.rs` (`#[serde(default = "on")]`, `Layout::fresh`) |
| Capa de traducción | `vendor\iced_core`, `vendor\iced_widget` (patch en `Cargo.toml`), `crates\yapfast-iced-kit\src\i18n.rs`, `assets\i18n\es.json`, las llamadas a `i18n::tr` del kit, `i18n::install()` en `crates\yapfast-iced\src\lib.rs` y `crash_dialog.rs` |
| Fechas en castellano | `crates\yapfast-core\src\clock.rs` (`spanish_dates`) y sus llamadas |
| Menú de bandeja y notificaciones en castellano | Lo reaplica `discfast-rebrand.py` (tabla `EXACT`) |
| Tema por defecto Hoguera (Bonfire), el primero de la lista; «Yap» renombrado a «Amber» | `crates\yapfast-core\src\theme.rs` (`BUILT_IN`, `chosen`), `crates\yapfast-iced\src\themes.rs` |
| Icono por tema | `src\icon.rs` (`themed`, `BRAND`), `crates\yapfast-iced\src\settings\desktop_icons.rs` |
| Acerca de sin enlaces a Yapfast | `crates\yapfast-iced\src\settings\pages\about.rs` |
| Informe de fallos a nuestro repo | `crates\yapfast-iced\src\crash_dialog.rs` (`ISSUE`) |
| Icono, instalador, scripts | `assets\icons\app\*`, `assets\icons\ui\logo.svg`, `packaging\windows\discfast.iss`, `packaging\windows\yapfast.rc`, `build.bat`, `release.bat`, `start.bat`, `scripts\discfast-*` |

`.github\` (la CI de Yapfast) y `AGENTS.md` no existen en DiscFast: si el merge
choca porque Yapfast los cambió, resuélvelo con `git rm -r .github AGENTS.md`
(el mini PC ya lo hace solo).

Si Yapfast cambia el icono (`assets\icons\app\icon.svg`, `yapfast.ico`,
`assets\icons\ui\logo.svg`), gana el nuestro: regenéralo con
`python scripts\discfast-icon.py`.

## Resolver conflictos

Cuando llega el aviso ⚠️ de conflicto, a mano en el PC:

1. `git fetch upstream --no-tags` y
   `git fetch upstream refs/tags/vX.Y.Z:refs/tags/yapfast-vX.Y.Z` (con otro
   nombre: las etiquetas de Yapfast chocan con las de DiscFast).
2. `git switch -c sync/vX.Y.Z` y `git merge yapfast-vX.Y.Z`.
3. En cada archivo en conflicto, quédate con el cambio de Yapfast **y**
   reaplica encima lo de DiscFast de la tabla anterior. Luego
   `python scripts\discfast-rebrand.py` y commit.
4. `git push minipc sync/vX.Y.Z`. La siguiente vuelta del PC la recoge y sigue
   desde la traducción (o `python scripts\discfast-sync.py` para no esperar).

## Seguridad

- Nada se publica si falla el merge, un test, el build, el smoke test, la
  traducción o el control de peso.
- Sin revisión humana: si a Yapfast le cuelan código malicioso en una release
  estable, llegaría a DiscFast. Lo que se acepta a cambio de no tener que
  pulsar nada. Los textos de Yapfast que van a Claude (textos nuevos y notas
  de la release) van sin herramientas: como mucho saldría una traducción rara.
- La clave `minisign.key` y el token de Telegram no salen del PC ni se
  escriben en logs. El mini PC no tiene ningún secreto.
- Nunca `git push --force`, no se reescribe historia y no toca otras ramas.

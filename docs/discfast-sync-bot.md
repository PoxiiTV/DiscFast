# Bot de Telegram: traer las versiones de Yapfast a DiscFast

Especificación del bot. DiscFast (`F:\Disscord2`,
rama `discfast`) es un fork privado de [Yapfast](https://github.com/yapfast/yapfast)
con marca, icono, interfaz en castellano y actualizaciones propias. El bot
trae cada versión nueva de Yapfast, vuelve a aplicar lo de DiscFast, compila,
pide permiso por Telegram y publica. Las copias instaladas se actualizan solas
desde las releases de `PoxiiTV/DiscFast`.

## Dónde corre

En el **PC Windows del dueño**, no en un servidor:

- La compilación necesita la toolchain de Windows: Rust (`rust-toolchain.toml`),
  Visual Studio Build Tools con C++, LLVM y NASM. `scripts\discfast-env.bat`
  la prepara y comprueba.
- La clave de firma vive en `%USERPROFILE%\.discfast\minisign.key` y **nunca**
  sale del PC: no se sube a Telegram, a GitHub ni a ningún otro servicio.

Stack libre: Node.js o Python, en long polling (sin webhook ni puertos abiertos).
Arranca con Windows: tarea programada o carpeta de Inicio.

## Configuración (`.env` del bot, fuera del repo de DiscFast)

| Variable | Qué es |
|---|---|
| `TELEGRAM_BOT_TOKEN` | Token de @BotFather |
| `TELEGRAM_OWNER_ID` | ID numérico del dueño. El bot **ignora** cualquier otro chat |
| `DISCFAST_REPO` | `F:\Disscord2` |
| `CHECK_EVERY_HOURS` | Cada cuánto mira Yapfast (p. ej. `6`) |
| `TRANSLATE_API_KEY` | Opcional: clave del servicio de traducción para los textos nuevos (ver paso 5) |

## Qué versiones seguir

Solo las **releases estables** de Yapfast: etiquetas `vX.Y.Z` sin guion.
Se ignoran las nightlies (`v0.6.0-nightly.…`) y los commits sueltos de `main`.

```bat
git -C F:\Disscord2 fetch upstream --tags
git -C F:\Disscord2 tag --list "v*" --sort=-v:refname
```

La versión nueva es la estable más alta que sea mayor que `version = "…"` de
`Cargo.toml` y que no esté ya fusionada (`git merge-base --is-ancestor <tag> HEAD`).

> El clon inicial es superficial (`--depth 50`). La primera vez ejecuta
> `git fetch --unshallow upstream`, o el merge no encontrará la base común.

## Flujo

Antes de empezar, el árbol tiene que estar limpio (`git status --porcelain`
vacío) y en la rama `discfast`. Si no lo está, avisa y no hagas nada.

1. **Aviso**: «🆕 Yapfast vX.Y.Z disponible. Preparo DiscFast vX.Y.Z…».
2. **Rama de trabajo**: `git switch -c sync/vX.Y.Z`.
3. **Merge**: `git merge --no-ff --no-edit vX.Y.Z`.
   - Si hay **conflictos**: `git merge --abort`, vuelve a `discfast`, borra la
     rama y manda por Telegram la lista de archivos en conflicto
     (`git diff --name-only --diff-filter=U`, tomada antes del abort). Fin: lo
     se resuelve a mano (ver «Resolver conflictos»).
4. **Rebrand**: `python scripts\discfast-rebrand.py`. Renombra a DiscFast los
   textos nuevos de Yapfast. Es idempotente.
5. **Castellano**: `python scripts\discfast-i18n.py missing`. Lista los textos
   nuevos sin traducir.
   - Sin `TRANSLATE_API_KEY`: esos textos salen en inglés. Manda el número y
     sigue.
   - Con la clave: `python scripts\discfast-i18n.py missing 1` escribe
     `target\i18n\chunk-00.json` (`{texto_inglés: "archivo:línea"}`).
     Tradúcelos con la API respetando las reglas de abajo, escribe
     `target\i18n\out-00.json` (`{texto_inglés: traducción}`) y ejecuta
     `python scripts\discfast-i18n.py merge`. Ese comando descarta las
     traducciones cuyos huecos no cuadran.
6. **Versión**: pon en `Cargo.toml` (`[package]`, línea `version = `) la misma
   versión que la de Yapfast, `X.Y.Z`. Si DiscFast saca una versión propia sin
   cambio de Yapfast, usa `X.Y.Z-1`, `-2`… y no la etiquetes como nightly.
7. **Changelog**: añade arriba de `CHANGELOG.md` una sección `## vX.Y.Z`
   bilingüe (`### 🇪🇸 Español` / `### 🇬🇧 English`) con viñetas en
   **negrita**. Resume las notas de la release de Yapfast
   (`gh release view vX.Y.Z --repo yapfast/yapfast`) y nombra a Yapfast como
   origen. `release.bat` publica esta sección como notas de la release y la app
   la muestra en Ajustes → Acerca de.
8. **Comprobar**, en orden; si algo falla, avisa con las últimas ~30 líneas y para:
   ```bat
   cmd /c "scripts\discfast-env.bat && cargo test --locked --profile fast -p yapfast-iced-kit i18n"
   cmd /c "scripts\discfast-env.bat && cargo test --locked --profile fast --bin discfast update::"
   cmd /c "build.bat < nul"
   dist\DiscFast-X.Y.Z-windows-x64-portable.exe --smoke-test
   ```
   El build tarda de 10 a 25 minutos y deja en `dist\` el portable y el
   instalador. `--smoke-test` debe terminar con `build check passed`.
   - Si la versión subió y `Cargo.lock` no cuadra (error de `--locked`),
     ejecuta una vez `cargo update -w` y vuelve a probar.
9. **Commit** en la rama de trabajo, con el autor de git del dueño (`Poxi`) y
   sin co-autores en el mensaje:
   `chore: sincroniza con Yapfast vX.Y.Z`.
10. **Pedir permiso** por Telegram con:
    - versión y enlace a las notas de Yapfast;
    - `git diff --stat discfast...sync/vX.Y.Z` resumido;
    - número de textos traducidos y de textos que siguen en inglés;
    - pesos del portable y del instalador. Si el `.exe` crece más de un 20 %
      respecto a la versión anterior, márcalo con ⚠️: suele ser señal de algo
      mal.

    Botones: **✅ Publicar** · **❌ Descartar**.
11. **✅ Publicar**:
    ```bat
    git switch discfast
    git merge --ff-only sync/vX.Y.Z
    git branch -d sync/vX.Y.Z
    cmd /c "publish.bat ""chore: sincroniza con Yapfast vX.Y.Z"" < nul"
    cmd /c "release.bat < nul"
    ```
    `publish.bat` sube a la rama `main` de GitHub una «foto» del código con un
    solo commit tuyo: el historial de Yapfast (con commits de otros autores) se
    queda en el PC, que lo necesita para los merges. Nunca hagas `git push` de
    la rama `discfast` directamente.
    `release.bat` vuelve a compilar, crea `SHA256SUMS.txt`, lo firma con la
    clave y crea la release `vX.Y.Z` en `PoxiiTV/DiscFast` con el instalador, el
    portable y las firmas. Responde con el enlace de la release.
    **❌ Descartar**: `git switch discfast` y `git branch -D sync/vX.Y.Z`.

## Comandos del bot

| Comando | Hace |
|---|---|
| `/estado` | Versión actual de DiscFast, la última de Yapfast y si hay una sincronización en curso |
| `/comprobar` | Mira Yapfast ahora, sin esperar al temporizador |
| `/log` | Últimas 30 líneas del último paso que falló |
| `/cancelar` | Para la sincronización en curso y deja `discfast` como estaba |

Una sola sincronización a la vez. Si el bot se reinicia a mitad, al arrancar
debe ver si hay una rama `sync/*` y ofrecer continuar o descartar.

## Reglas para traducir textos nuevos (paso 5)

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
choca porque Yapfast los cambió, resuélvelo con `git rm -r .github AGENTS.md`.

Si Yapfast cambia el icono (`assets\icons\app\icon.svg`, `yapfast.ico`,
`assets\icons\ui\logo.svg`), gana el nuestro: regenéralo con
`python scripts\discfast-icon.py`.

## Resolver conflictos

1. `git switch -c sync/vX.Y.Z` y `git merge vX.Y.Z`.
2. En cada archivo en conflicto, quédate con el cambio de Yapfast **y**
   reaplica encima lo de DiscFast de la tabla anterior.
3. Sigue el flujo desde el paso 4.

## Seguridad

- El bot solo obedece a `TELEGRAM_OWNER_ID`. Cualquier otro mensaje se ignora
  sin responder.
- Nada se publica sin pulsar **✅ Publicar**. Ese botón es la revisión humana:
  si a Yapfast le cuelan código malicioso, aquí es donde se para.
- La clave `minisign.key` y los tokens no se mandan nunca por Telegram ni se
  escriben en logs.
- El bot no hace `git push --force`, no reescribe historia y no toca otras
  ramas.

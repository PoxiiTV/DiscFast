# Renames what the user sees from Yapfast to DiscFast. Internal names (crates,
# modules, env vars, file names in the data folder) stay `yapfast`, so merging
# upstream keeps working: after each merge, run this again. It is idempotent.
#   python scripts/discfast-rebrand.py
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Code: every non-comment line of the Rust sources, except lines that name a
# file on disk (include_str!/include_bytes!), whose path must stay, and lines
# marked `// keep: upstream name`, which credit Yapfast on purpose.
SKIP_LINE = re.compile(r'^\s*//|include_(str|bytes)!|// keep: upstream name')

# Exact edits outside the general rule: data folder, URI scheme, exe name.
EXACT = {
    'crates/yapfast-core/src/lib.rs': [
        ('ProjectDirs::from("io.github", "yapfast", "DiscFast")', 'ProjectDirs::from("io.github", "poxi", "DiscFast")'),
    ],
    'src/protocol.rs': [
        (r'Software\Classes\yapfast', r'Software\Classes\discfast'),
        ('command.contains("yapfast.exe")', 'command.contains("discfast.exe")'),
    ],
    # The tray menu is native: Windows' menus never pass through the Spanish table.
    'src/tray.rs': [
        ('"Open DiscFast"', '"Abrir DiscFast"'),
        ('"Disconnect"', '"Desconectar"'),
        ('"Check for updates"', '"Buscar actualizaciones"'),
        ('"Restart DiscFast"', '"Reiniciar DiscFast"'),
        ('"Quit"', '"Salir"'),
    ],
    'src/notify.rs': [
        ('"New message".into()', '"Mensaje nuevo".into()'),
        ('"Open".into()]', '"Abrir".into()]'),
    ],
    'src/main.rs': [
        ('scheme.eq_ignore_ascii_case("yapfast")', 'scheme.eq_ignore_ascii_case("discfast")'),
    ],
}


def rust_files():
    for base in ('src', 'crates'):
        yield from (ROOT / base).rglob('*.rs')


def main():
    changed = 0
    for path in rust_files():
        text = path.read_text(encoding='utf-8')
        lines = text.split('\n')
        out = [l if SKIP_LINE.search(l) else l.replace('Yapfast', 'DiscFast') for l in lines]
        new = '\n'.join(out)
        rel = path.relative_to(ROOT).as_posix()
        for old, repl in EXACT.get(rel, []):
            new = new.replace(old, repl)
        if new != text:
            path.write_text(new, encoding='utf-8', newline='')
            changed += 1
    print(f'{changed} files changed')


if __name__ == '__main__':
    main()

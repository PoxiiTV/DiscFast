#!/usr/bin/env python3
# Mini PC half of the Yapfast -> DiscFast sync (docs/discfast-sync-bot.md).
# Runs daily from cron on the mini PC (LXC 102), copied to /opt/discfast-sync/sync.py:
#   - looks for a new stable Yapfast release (tags vX.Y.Z, no nightlies);
#   - merges it into DiscFast, reapplies the brand and counts the texts with no Spanish;
#   - pushes the result as branch sync/vX.Y.Z to the hub repo (discfast.git), where the
#     Windows PC picks it up to translate, build, sign and publish.
# It never talks to Telegram: it leaves estado/<tag>.json and the PC sends the notices.
#   python3 sync.py                 daily run
#   python3 sync.py --seco          does the work in trabajo/ but pushes and records nothing
#   python3 sync.py --seco --ref upstream/main   dry run against any ref (tests)
import argparse
import datetime
import fcntl
import json
import re
import subprocess
import sys
from pathlib import Path

BASE = Path('/opt/discfast-sync')
HUB = BASE / 'discfast.git'
WORK = BASE / 'trabajo'
ESTADO = BASE / 'estado'
UPSTREAM = 'https://github.com/yapfast/yapfast.git'
STABLE = re.compile(r'^v(\d+)\.(\d+)\.(\d+)$')
# Conflicts the doc resolves without a person: Yapfast's CI and agent notes don't exist in
# DiscFast, and our icon always wins over theirs.
OURS_ALWAYS = ('assets/icons/app/', 'assets/icons/ui/logo.svg', 'packaging/windows/discfast.iss', 'packaging/windows/yapfast.rc')


def ahora():
    return datetime.datetime.now().astimezone().isoformat(timespec='seconds')


def git(*args, check=True):
    r = subprocess.run(['git', '-C', str(WORK), *args], capture_output=True, text=True)
    if check and r.returncode:
        raise RuntimeError(f'git {" ".join(args)}: {(r.stderr or r.stdout).strip()[-600:]}')
    return r.stdout.strip()


def guardar(nombre, datos, seco):
    if seco:
        print(f'[seco] {nombre}: {json.dumps(datos, ensure_ascii=False)}')
        return
    ESTADO.mkdir(parents=True, exist_ok=True)
    tmp = ESTADO / f'.{nombre}.tmp'
    tmp.write_text(json.dumps(datos, ensure_ascii=False, indent=1), encoding='utf-8')
    tmp.replace(ESTADO / nombre)


def leer(nombre):
    try:
        return json.loads((ESTADO / nombre).read_text(encoding='utf-8'))
    except (OSError, ValueError):
        return None


def estables():
    tags = [t for t in git('tag', '-l', 'v*').split() if STABLE.match(t)]
    return sorted(tags, key=lambda t: tuple(int(x) for x in STABLE.match(t).groups()))


def es_ancestro(a, b):
    return subprocess.run(['git', '-C', str(WORK), 'merge-base', '--is-ancestor', a, b]).returncode == 0


def limpiar():
    git('merge', '--abort', check=False)
    git('reset', '-q', '--hard')
    git('clean', '-qfd')


def faltan():
    """Texts of the working tree with no Spanish (discfast-i18n.py missing)."""
    r = subprocess.run(['python3', 'scripts/discfast-i18n.py', 'missing', '1'], cwd=WORK, capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(f'i18n missing: {(r.stderr or r.stdout).strip()[-600:]}')
    return set(json.loads((WORK / 'target/i18n/chunk-00.json').read_text(encoding='utf-8')))


def preparar(tag, ref, base, seco):
    rama = f'sync/{tag}'
    limpiar()
    git('checkout', '-q', '-f', '--detach', base)
    antes = faltan()  # DiscFast already leaves these in English on purpose
    git('checkout', '-q', '-f', '-B', rama, base)
    r = subprocess.run(['git', '-C', str(WORK), 'merge', '--no-ff', '--no-edit', '-m', f'chore: fusiona Yapfast {tag}', ref],
                       capture_output=True, text=True)
    if r.returncode:
        choques = [f for f in git('diff', '--name-only', '--diff-filter=U').splitlines() if f]
        if not choques:  # not a conflict: git failed for another reason
            limpiar()
            raise RuntimeError(f'merge: {(r.stderr or r.stdout).strip()[-600:]}')
        for f in choques:
            if f.startswith('.github/') or f == 'AGENTS.md':
                git('rm', '-q', '-r', '--', f, check=False)
            elif f.startswith(OURS_ALWAYS):
                git('checkout', '--ours', '--', f)
                git('add', '--', f)
        quedan = [f for f in git('diff', '--name-only', '--diff-filter=U').splitlines() if f]
        if quedan:
            git('merge', '--abort', check=False)
            limpiar()
            git('checkout', '-q', '-f', '--detach', base)
            return {'estado': 'conflicto', 'archivos': quedan}
        git('commit', '-q', '--no-edit')
    # Yapfast's CI and agent notes, if the merge brought them in without a conflict.
    sobra = [p for p in ('.github', 'AGENTS.md') if (WORK / p).exists()]
    if sobra:
        git('rm', '-q', '-r', '--', *sobra)
        git('commit', '-q', '-m', f'chore: fuera la CI de Yapfast {tag}')
    marca = subprocess.run(['python3', 'scripts/discfast-rebrand.py'], cwd=WORK, capture_output=True, text=True)
    if marca.returncode:
        raise RuntimeError(f'rebrand: {(marca.stderr or marca.stdout).strip()[-600:]}')
    if git('status', '--porcelain'):
        git('add', '-A')
        git('commit', '-q', '-m', f'chore: marca DiscFast en Yapfast {tag}')
    datos = {
        'estado': 'preparada',
        'cabeza': git('rev-parse', 'HEAD'),
        'textos_nuevos': len(faltan() - antes),
        'cambios': git('diff', '--shortstat', f'{base}...HEAD'),
    }
    if not seco:
        git('push', '-q', 'hub', f'{rama}:refs/heads/{rama}')
    git('checkout', '-q', '-f', '--detach', base)
    return datos


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--seco', action='store_true')
    p.add_argument('--ref', help='prepara contra esta referencia en vez de la última estable (pruebas, con --seco)')
    a = p.parse_args()
    if a.ref and not a.seco:
        sys.exit('--ref solo con --seco')

    BASE.mkdir(parents=True, exist_ok=True)
    cerrojo = open(BASE / '.lock', 'w')
    try:
        fcntl.flock(cerrojo, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        print(f'{ahora()} otra ejecución en marcha')
        return

    ultima = {'fecha': ahora()}
    try:
        git('fetch', '-q', '--prune', 'hub')
        git('fetch', '-q', '--tags', 'upstream')
        base = git('rev-parse', '-q', '--verify', 'refs/remotes/hub/discfast', check=False)
        if not base:
            raise RuntimeError('el hub no tiene la rama discfast: el PC aún no la ha subido')
        tags = estables()
        tag = a.ref.replace('/', '-') if a.ref else (tags[-1] if tags else None)
        ref = a.ref or tag
        ultima['yapfast'] = tags[-1] if tags else None
        if not tag:
            ultima['resultado'] = 'sin versiones estables'
        elif not a.ref and es_ancestro(tag, base):
            ultima['resultado'] = 'al día'
        elif not a.ref and git('rev-parse', '-q', '--verify', f'refs/remotes/hub/sync/{tag}', check=False):
            ultima['resultado'] = f'{tag} preparada, esperando al PC'
        elif not a.ref and (leer(f'{tag}.json') or {}).get('estado') == 'conflicto' and leer(f'{tag}.json').get('base') == base:
            ultima['resultado'] = f'{tag} con conflictos, esperando a que se resuelvan a mano'
        else:
            datos = {'version': tag, 'fecha': ahora(), 'base': base, **preparar(tag, ref, base, a.seco)}
            guardar(f'{tag}.json', datos, a.seco)
            ultima['resultado'] = f'{tag} {datos["estado"]}'
    except Exception as e:  # noqa: BLE001 - everything ends up in the state the PC reads
        ultima['resultado'] = 'error'
        ultima['motivo'] = str(e)[-800:]
    guardar('ultima.json', ultima, a.seco)
    print(f'{ultima["fecha"]} {ultima["resultado"]} {ultima.get("motivo", "")}'.rstrip())


if __name__ == '__main__':
    main()

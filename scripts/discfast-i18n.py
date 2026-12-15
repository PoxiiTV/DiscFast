# The Spanish table, assets/i18n/es.json, against the code's English.
#   python scripts/discfast-i18n.py missing [N]   texts with no translation; with N, also
#                                                  writes them in N chunks to target/i18n/
#   python scripts/discfast-i18n.py merge         adds target/i18n/out-*.json to the table
#   python scripts/discfast-i18n.py stale         entries the code no longer has
# A key is the text as the interface shows it; a format! string's holes are `{}`.
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TABLE = ROOT / 'assets/i18n/es.json'
OUT = ROOT / 'target/i18n'
SOURCES = ['crates/yapfast-iced/src', 'crates/yapfast-iced-kit/src', 'crates/yapfast-core/src',
           'crates/yapfast-plugins/src', 'crates/yapfast-discord/src', 'crates/yapfast-plugin-api/src', 'src']
# Calls whose strings never reach the interface: logs, assertions, attributes.
SKIP_CALL = re.compile(r'(tracing::\w+|\b(?:trace|debug|info|warn|error|assert\w*|debug_assert\w*|panic|unreachable|todo|unimplemented|dbg)!|\.expect|#\[\w+|#!\[\w+|include_\w+!|env!|concat!|cfg!)\s*[(\[=]?\s*$')
HOLE = re.compile(r'\{[A-Za-z0-9_.]*(?::[^{}]*)?\}')


def literals(text):
    """(string value, line, raw) for every string literal outside comments, with the
    code before it on the same call, so log and assert calls can be told apart."""
    i, n, line = 0, len(text), 1
    stack = []  # code before each open paren, to know the call a literal is in
    recent = ''
    while i < n:
        c = text[i]
        if c == '\n':
            line += 1
        if text.startswith('//', i):
            j = text.find('\n', i)
            i = n if j < 0 else j
            continue
        if text.startswith('/*', i):
            depth, i = 1, i + 2
            while i < n and depth:
                if text.startswith('/*', i):
                    depth, i = depth + 1, i + 2
                elif text.startswith('*/', i):
                    depth, i = depth - 1, i + 2
                else:
                    line += text[i] == '\n'
                    i += 1
            continue
        m = re.match(r'b?r(#*)"', text[i:i + 12]) if c in 'br' and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == '_')) else None
        if m:
            hashes = m.group(1)
            start = i + m.end()
            end = text.find('"' + hashes, start)
            value = text[start:end]
            yield value, line, True, context(stack, recent), text.startswith('b', i)
            line += value.count('\n')
            i = end + 1 + len(hashes)
            recent = ''
            continue
        if c == '"' or (c == 'b' and text.startswith('b"', i) and not (text[i - 1].isalnum() or text[i - 1] == '_')):
            byte = c == 'b'
            j = i + (2 if byte else 1)
            buf = []
            start_line = line
            while j < n and text[j] != '"':
                if text[j] == '\\':
                    nxt = text[j + 1]
                    if nxt == '\n':  # line continuation: skip the newline and the indent
                        line += 1
                        j += 2
                        while j < n and text[j] in ' \t\r\n':
                            line += text[j] == '\n'
                            j += 1
                        continue
                    if nxt == 'u':
                        k = text.index('}', j)
                        buf.append(chr(int(text[j + 3:k], 16)))
                        j = k + 1
                        continue
                    buf.append({'n': '\n', 't': '\t', 'r': '\r', '0': '\0', '\\': '\\', '"': '"', "'": "'"}.get(nxt, nxt))
                    j += 2
                    continue
                line += text[j] == '\n'
                buf.append(text[j])
                j += 1
            yield ''.join(buf), start_line, False, context(stack, recent), byte
            i = j + 1
            recent = ''
            continue
        if c == "'":  # a char literal, or a lifetime
            m = re.match(r"'(\\u\{[0-9a-fA-F]+\}|\\.|[^\\'])'", text[i:i + 12])
            if m:
                i += m.end()
                continue
        if c in '([{':
            stack.append(recent)
            recent = ''
        elif c in ')]}':
            recent = stack.pop() if stack else ''
            recent = ''
        else:
            recent = (recent + c)[-80:]
        i += 1


def context(stack, recent):
    return (stack[-1] if stack else '') + '(' + recent


def in_skipped_call(stack_context):
    head = stack_context.split('(')[0]
    return bool(SKIP_CALL.search(head)) or head.rstrip().endswith(('#', '#!'))


def key_of(value):
    """The text as shown: a format string's holes become `{}`."""
    if '{' in value and HOLE.search(value):
        value = HOLE.sub('\0', value).replace('{{', '{').replace('}}', '}').replace('\0', '{}')
    return value


def shown(key):
    if not 2 <= len(key) <= 400 or not re.search(r'[A-Za-z]{2}', key.replace('{}', '')):
        return False
    if re.fullmatch(r'[a-z0-9_.:/\-#@%&=?+*<>|\\\[\]{}()]+', key):  # an identifier, path, key or URL
        return False
    if re.match(r'^(https?|wss?|file|mailto)://', key) or key.startswith(('application/', 'image/', 'video/', 'audio/', 'text/')):
        return False
    if key.endswith(('.rs', '.json', '.svg', '.png', '.toml')) and ' ' not in key:
        return False
    return ' ' in key or key[0].isupper()


def code_texts():
    found = {}
    for base in SOURCES:
        for path in sorted((ROOT / base).rglob('*.rs')):
            rel = path.relative_to(ROOT).as_posix()
            if '/tests/' in rel or rel.endswith(('/tests.rs', '_tests.rs')) or '/testing' in rel:
                continue
            text = path.read_text(encoding='utf-8')
            # Unit tests sit in a `#[cfg(test)] mod` at the end of the file.
            cut = re.search(r'^#\[cfg\(test\)\]\s*\n\s*mod ', text, re.M)
            if cut:
                text = text[:cut.start()]
            for value, line, raw, ctx, byte in literals(text):
                if byte or in_skipped_call(ctx):
                    continue
                key = key_of(value)
                if shown(key):
                    found.setdefault(key, f'{rel}:{line}')
    return found


def table():
    return json.loads(TABLE.read_text(encoding='utf-8')) if TABLE.exists() else {}


def save(entries):
    TABLE.write_text(json.dumps(dict(sorted(entries.items())), ensure_ascii=False, indent=1) + '\n', encoding='utf-8')


def main():
    command = sys.argv[1] if len(sys.argv) > 1 else 'missing'
    if command == 'missing':
        have = table()
        missing = {k: v for k, v in code_texts().items() if k not in have}
        print(f'{len(missing)} texts with no translation')
        if len(sys.argv) > 2:
            chunks = int(sys.argv[2])
            OUT.mkdir(parents=True, exist_ok=True)
            for old in OUT.glob('chunk-*.json'):
                old.unlink()
            # Chunks by file, so one translator sees a screen's texts together.
            items = sorted(missing.items(), key=lambda kv: kv[1])
            size = -(-len(items) // chunks)
            for index in range(chunks):
                part = dict(items[index * size:(index + 1) * size])
                (OUT / f'chunk-{index:02}.json').write_text(json.dumps(part, ensure_ascii=False, indent=1), encoding='utf-8')
            print(f'wrote {chunks} chunks to {OUT}')
        else:
            for key, where in list(missing.items())[:60]:
                print(f'{where}\t{key!r}')
    elif command == 'merge':
        entries = table()
        added = 0
        for out in sorted(OUT.glob('out-*.json')):
            for english, spanish in json.loads(out.read_text(encoding='utf-8')).items():
                if spanish and english not in entries:
                    if english.count('{}') != spanish.count('{}') + len(re.findall(r'\{\d+\}', spanish)):
                        print(f'skipped, holes differ: {english!r} -> {spanish!r}')
                        continue
                    entries[english] = spanish
                    added += 1
        save(entries)
        print(f'{added} added, {len(entries)} in the table')
    elif command == 'stale':
        texts = code_texts()
        for key in table():
            if key not in texts:
                print(repr(key))


if __name__ == '__main__':
    main()

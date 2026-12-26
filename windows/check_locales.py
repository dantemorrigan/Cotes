"""Reject hard-coded Russian UI strings and mismatched translation placeholders."""
from pathlib import Path
import re

root = Path(__file__).parent
cyrillic = re.compile('[А-Яа-яЁё]')
pair = re.compile(r'(?:tr|tf)!\(\s*"([^"\n]*)",\s*"([^"\n]*)"')
count = 0

def check(m):
    global count
    ru, en = m.groups()
    if not cyrillic.search(ru) and ru not in ('ru', '%d.%m.%Y'):
        raise ValueError(f'Missing Russian text in {ru!r}')
    if not en.strip() or cyrillic.search(en):
        raise ValueError(f'Missing English text for {ru!r}')
    fields = r'\{[^}]*\}'
    assert sorted(re.findall(fields, ru)) == sorted(re.findall(fields, en)), ru
    count += 1
    return ''

for path in sorted((root / 'src').rglob('*.rs')):
    source = path.read_text(encoding='utf-8').split('#[cfg(test)]\nmod tests')[0]
    source = pair.sub(check, source)
    if path.name == 'selection.rs':
        source = source.split('#[test]')[0]
    if path.name == 'tray.rs':
        source = source.replace('w!("Открыть Cotes")', '').replace('w!("Выйти")', '')
        assert 'w!("Open Cotes")' in source and 'w!("Quit")' in source
    for literal in re.findall(r'"([^"\n]*)"',source):
        if cyrillic.search(literal) and literal not in ('е','Русский'):
            raise ValueError(f'{path}: unlocalized {literal!r}')
assert not cyrillic.search((root / 'assets/sign-in.html').read_text(encoding='utf-8'))
assert count > 180
print(f'{count} bilingual pairs checked')

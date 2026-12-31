#!/usr/bin/env python3
"""Собирает licenses/ из библиотек, которые действительно попадают в Vigil.exe для Windows.

    python scripts/licenses.py          записать
    python scripts/licenses.py --check  проверить, что записанное не устарело

Берёт тексты из скачанных cargo исходников. Библиотека без текста лицензии останавливает сборку,
пока для неё не найдётся текст ниже.
"""
import json, os, re, shutil, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, 'licenses')
TARGET = 'x86_64-pc-windows-msvc'
NAME = re.compile(r'^(licen[sc]e|copying|copyright|unlicense|notice)', re.I)


def crates():
    m = json.loads(subprocess.run(['cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform', TARGET],
                                  cwd=ROOT, check=True, capture_output=True, text=True, encoding='utf-8').stdout)
    nodes = {n['id']: n for n in m['resolve']['nodes']}
    seen, todo = set(), [m['resolve']['root']]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        # Сборочные и тестовые зависимости в программу не попадают.
        todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
    return sorted((p for p in m['packages'] if p['id'] in seen and p['source']), key=lambda p: (p['name'], p['version']))


def texts(p):
    d = os.path.dirname(p['manifest_path'])
    files = [f for f in sorted(os.listdir(d)) if NAME.match(f) and os.path.isfile(os.path.join(d, f))]
    return [open(os.path.join(d, f), encoding='utf-8', errors='replace').read().replace('\r\n', '\n').strip() for f in files]


def build():
    groups, bare = {}, []
    listed = []
    for p in crates():
        name = f"{p['name']} {p['version']}"
        listed.append(f"{name}: {p['license'] or 'см. текст'}{', ' + p['repository'] if p['repository'] else ''}")
        t = texts(p)
        if not t:
            bare.append((name, p['license'], ', '.join(p['authors'])))
        for x in t:
            groups.setdefault(x, []).append(name)
    s = ['Библиотеки, из которых собран Vigil.exe, и тексты их лицензий.', 'Файл создаёт scripts/licenses.py.', '']
    s += listed
    if bare:
        s += ['', 'В этих библиотеках авторы указали лицензию, но не приложили её текст. Тексты самих лицензий есть ниже у других библиотек.', '']
        s += [f'{n}: {l}{". Авторы: " + a if a else ""}' for n, l, a in bare]
    for x, names in sorted(groups.items(), key=lambda g: g[1]):
        s += ['', '=' * 80, ', '.join(names), '=' * 80, '', x]
    return '\n'.join(s) + '\n', bare


def main():
    text, bare = build()
    path = os.path.join(OUT, 'rust-libraries.txt')
    if '--check' in sys.argv:
        have = open(path, encoding='utf-8').read() if os.path.exists(path) else ''
        if have != text:
            sys.exit('licenses/rust-libraries.txt устарел: запустите python scripts/licenses.py')
        return print('лицензии на месте')
    os.makedirs(OUT, exist_ok=True)
    open(path, 'w', encoding='utf-8', newline='\n').write(text)
    fonts = os.path.join(OUT, 'fonts')
    shutil.rmtree(fonts, ignore_errors=True)
    shutil.copytree(os.path.join(ROOT, 'ui', 'fonts', 'licenses'), fonts)
    print(len(text), 'знаков; без текста:', [f'{n} ({l})' for n, l, _ in bare])


main()

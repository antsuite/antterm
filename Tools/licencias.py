#!/usr/bin/env python3
"""Reúne los avisos de licencia de lo que va enlazado en los binarios. Escribe en la salida estándar.

Necesita los crates de Linux ya descargados, así que se ejecuta en el entorno de Podman:
  Tools/linux.sh python3 /src/Tools/licencias.py > Resources/AVISOS-TERCEROS.txt
Con --check avisa si el archivo guardado ya no corresponde a las dependencias.
"""
import json, os, re, shutil, subprocess, sys, tempfile
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
with tempfile.TemporaryDirectory() as t:  # el proyecto puede estar montado en solo lectura
    shutil.copytree(os.path.join(root, "rust"), t + "/rust", ignore=shutil.ignore_patterns("target"))
    def cargo(*a):
        return subprocess.run(["cargo", *a, "--locked"], cwd=t + "/rust", check=True, capture_output=True, text=True).stdout
    # Los crates que solo intervienen al compilar no acaban en el binario.
    tree = cargo("tree", "-p", "antterm", "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}")
    linked = {tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()}
    packages = {(p["name"], "v" + p["version"]): p for p in json.loads(cargo("metadata", "--format-version", "1"))["packages"]}

def text(folder, pattern):
    names = sorted(n for n in os.listdir(folder) if re.fullmatch(pattern, n, re.I))
    return "\n\n".join(open(os.path.join(folder, n), encoding="utf-8").read().strip() for n in names)

groups, missing = {}, []
for key in sorted(linked):
    p = packages[key]
    if p["source"] is None: continue
    folder = os.path.dirname(p["manifest_path"])
    # Donde se puede elegir, MIT.
    body = text(folder, r"(LICENSE|COPYING)[-.]MIT.*") or text(folder, r"(LICENSE|COPYING|COPYRIGHT)(\.(txt|md))?")
    if not body: missing.append(p["name"])
    groups.setdefault(body, []).append(f'{p["name"]} {p["version"]}')
if missing: sys.exit("Sin texto de licencia: " + ", ".join(missing))
ident = next(p for k, p in packages.items() if k[0] == "unicode-ident")
unicode = text(os.path.dirname(ident["manifest_path"]), "LICENSE-UNICODE")
assert unicode, "falta la licencia de Unicode"

line = "=" * 78
out = ["antTerm third-party notices · Avisos de terceros de antTerm\n\n"
       "The macOS app links the libc crate and the Rust standard library. The Linux app also\n"
       "links the other crates in this list; GTK is provided by the system. Notices for the\n"
       "standard library are separate, in COPYRIGHT-library.html, next to each binary.\n"
       "\n"
       "La app de macOS enlaza el crate libc y la biblioteca estándar de Rust. La de Linux,\n"
       "además, los demás crates de esta lista; GTK la pone el sistema. Los avisos de la\n"
       "biblioteca estándar van aparte, en COPYRIGHT-library.html, junto a cada binario."]
out += [f"{line}\n{', '.join(names)}\n{line}\n\n{body}" for body, names in sorted(groups.items(), key=lambda g: g[1])]
out.append(f"{line}\nWidth tables · Tablas de anchura: Unicode Character Database\n{line}\n\n{unicode}")
out = "\n\n".join(out) + "\n"
if "--check" in sys.argv:
    if open(os.path.join(root, "Resources/AVISOS-TERCEROS.txt"), encoding="utf-8").read() != out:
        sys.exit("Resources/AVISOS-TERCEROS.txt no está al día: vuelve a generarlo.")
    print("✓ avisos de terceros al día")
else: sys.stdout.write(out)

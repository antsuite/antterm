use super::tabs::Dir;
use crate::tasks::*;
use std::path::{Path, PathBuf};

/// Una carpeta personal con estos archivos; los acabados en `/` son carpetas.
fn tree(files: &[(&str, &str)]) -> (Dir, PathBuf) {
    let d = Dir::new();
    std::fs::create_dir_all(&d.0).unwrap();
    let home = d.0.canonicalize().unwrap();
    for (p, text) in files {
        let p = home.join(p);
        if text.is_empty() && p.to_string_lossy().ends_with('/') {
            std::fs::create_dir_all(p).unwrap();
            continue;
        }
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap()
    }
    (d, home)
}
fn commands(home: &Path, dir: &str) -> Vec<String> {
    find_in(&home.join(dir), home).into_iter().map(|t| t.command).collect()
}
/// Las de un solo archivo, como «nombre: detalle».
fn one(file: &str, text: &str) -> Vec<String> {
    let (_d, home) = tree(&[(&format!("p/{file}"), text)]);
    find_in(&home.join("p"), &home).iter().map(|t| format!("{}{}: {}", t.name, if t.needs_args { "…" } else { "" }, t.detail)).collect()
}

#[test]
fn node_scripts() {
    let text = r#"{"scripts": {"dev": "vite\n --host", "build": "tsc", "prebuild": "rm -r dist", "prepare": "husky", "nada": 3}}"#;
    assert_eq!(one("package.json", text), ["dev: vite --host", "build: tsc", "prepare: husky"]);
    for bad in ["", "[]", "{", r#"{"scripts": []}"#] {
        assert!(one("package.json", bad).is_empty());
    }
    assert_eq!(one("package.json", "\u{feff}{\"scripts\":{\"a\":\"b\"}}"), ["a: b"]);
}
#[test]
fn node_manager() {
    let s = r#"{"scripts":{"dev":"x"}}"#;
    let run = |files: &[(&str, &str)], dir: &str| {
        let (_d, home) = tree(files);
        commands(&home, dir)[0].clone()
    };
    assert_eq!(run(&[("p/package.json", s)], "p"), "npm run dev");
    for (lock, tool) in [("pnpm-lock.yaml", "pnpm"), ("yarn.lock", "yarn"), ("bun.lock", "bun"), ("bun.lockb", "bun"), ("package-lock.json", "npm")] {
        assert_eq!(run(&[("p/package.json", s), (&format!("p/{lock}"), "x")], "p"), format!("{tool} run dev"));
    }
    // El del monorepo, y `packageManager` antes que el archivo de bloqueo.
    assert_eq!(run(&[("p/.git/", ""), ("p/pnpm-lock.yaml", "x"), ("p/a/package.json", s)], "p/a"), "pnpm run dev");
    let own = r#"{"packageManager":"yarn@4.1.0","scripts":{"dev":"x"}}"#;
    assert_eq!(run(&[("p/package.json", own), ("p/package-lock.json", "x")], "p"), "yarn run dev");
    // Uno inventado no llega al comando.
    assert_eq!(run(&[("p/package.json", r#"{"packageManager":"rm -rf@1","scripts":{"dev":"x"}}"#)], "p"), "npm run dev");
}
#[test]
fn make_targets() {
    let text = "\
CC := gcc
X = a:b
url ?= http://x
include otro.mk
.PHONY: build web/dist \\
  test
# Compila todo
build: main.o ## Compila
\tcc a:b
main.o: main.c
\tcc
out/bin: x
web/dist:
# Prueba

test:: build
%.o: %.c
$(OBJ): x
debug: CFLAGS = -g
# Limpia
clean debug: ; rm -f x=1
define PLANTILLA
falsa: x
endef
build: otra
.oculta:
";
    assert_eq!(one("Makefile", text), ["build: Compila", "web/dist: ", "test: ", "clean: Limpia", "debug: Limpia"]);
}
#[test]
fn just_recipes() {
    let text = "\
set shell := ['bash', '-c']
version := '1:2'
alias b := build
import 'x:y'
# Compila
[group('a')]
build target='a:b' *resto:
    echo x: y
@serve: build
_oculta:
[private]
tampoco:
# Publica

deploy env +hosts: build
";
    assert_eq!(one("justfile", text), ["build: Compila", "serve: ", "deploy…: "]);
}
#[test]
fn taskfile() {
    let text = "\
version: '3'
vars:
  tasks: no
tasks:
  # nota
  build:
    desc: \"Compila todo\"
    cmds:
      - desc: no
  docker:up: docker compose up
  'con comillas':
    desc: Rara # nota
  oculta:
    internal: true
  \"*-x\":
    desc: x
includes:
  otro: x
";
    assert_eq!(one("Taskfile.yml", text), ["build: Compila todo", "docker:up: docker compose up", "con comillas: Rara"]);
}
#[test]
fn fixed_and_composer() {
    let names = |f: &[(&str, &str)]| {
        let (_d, home) = tree(f);
        commands(&home, "p")
    };
    assert_eq!(names(&[("p/Cargo.toml", "[package]\nname='a'"), ("p/src/main.rs", "x")]), ["cargo build", "cargo check", "cargo test", "cargo run"]);
    assert_eq!(names(&[("p/Cargo.toml", "[workspace]")]), ["cargo build", "cargo check", "cargo test"]);
    assert_eq!(names(&[("p/go.mod", "module x"), ("p/main.go", "x")]), ["go build ./...", "go test ./...", "go vet ./...", "go run ."]);
    assert_eq!(names(&[("p/Package.swift", "x")]), ["swift build", "swift test"]);
    assert_eq!(names(&[("p/Package.swift", ".executableTarget(")]), ["swift build", "swift test", "swift run"]);
    let c = r#"{"scripts":{"test":["phpunit","stan"],"post-install-cmd":"x","lint":"cs"},"scripts-descriptions":{"lint":"Estilo"}}"#;
    assert_eq!(one("composer.json", c), ["test: phpunit && stan", "lint: Estilo"]);
}
#[test]
fn folders() {
    let mk = "a:\n";
    let (_d, home) = tree(&[
        ("Makefile", mk), ("r/.git/", ""), ("r/Makefile", mk), ("r/w/Makefile", mk), ("r/w/web/package.json", r#"{"scripts":{"x":"y"}}"#), ("r/w/con espacio/Cargo.toml", "[package]"),
        ("r/w/go/go.mod", "module"), ("r/w/s/Package.swift", ""), ("r/w/j/justfile", mk), ("r/w/c/composer.json", r#"{"scripts":{"x":"y"}}"#), ("r/w/t/taskfile.yaml", "tasks:\n  x: y"),
        ("r/w/node_modules/Makefile", mk), ("r/w/.oculta/Makefile", mk), ("r/w/a/b/Makefile", mk), ("suelto/x/y/f", "f"), ("suelto/Makefile", mk),
    ]);
    let all = commands(&home, "r/w");
    assert_eq!(all, [
        "make a", "make -C .. a", "composer -d c run x", "cargo build --manifest-path 'con espacio/Cargo.toml'", "cargo check --manifest-path 'con espacio/Cargo.toml'",
        "cargo test --manifest-path 'con espacio/Cargo.toml'", "go build -C go ./...", "go test -C go ./...", "go vet -C go ./...", "just --justfile j/justfile a",
        "swift build --package-path s", "swift test --package-path s", "task -d t x", "npm --prefix web run x",
    ]);
    let sources: Vec<String> = find_in(&home.join("r/w"), &home).into_iter().map(|t| t.source).collect();
    assert_eq!([&sources[0], &sources[1], &sources[2]], ["Makefile", "../Makefile", "c/composer.json"]);
    // Fuera de un repositorio se sube hasta la personal, sin contarla ni mirar sus carpetas: en macOS pediría permisos.
    assert_eq!(commands(&home, "suelto/x/y"), ["make -C ../.. a"]);
    assert_eq!(commands(&home, ""), ["make a"]);
    // Fuera de la personal, solo la propia y las que cuelgan de ella.
    assert_eq!(find_in(&home.join("suelto/x"), Path::new("/no/existe")).len(), 0);
    assert!(find_in(Path::new("/no/existe"), &home).is_empty());
}
#[test]
fn hostile_names() {
    let text = r#"{"scripts":{"a; rm -rf ~":"1","it's":"2","$(x)":"3","-x":"4","a\nb":"5","a\\b":"6","":"7","ñ":"8","a:b@c":"9"}}"#;
    let (_d, home) = tree(&[("p/package.json", text), ("p/$(x)/Makefile", "a:\n"), ("p/-f/Makefile", "a:\n")]);
    assert_eq!(commands(&home, "p"), ["npm run 'a; rm -rf ~'", r"npm run 'it'\''s'", "npm run '$(x)'", "npm run 'ñ'", "npm run a:b@c", "make -C '$(x)' a"]);
    // El detalle no lleva controles.
    assert_eq!(one("package.json", "{\"scripts\":{\"a\":\"x\\u001b[31m\\ty\"}}"), ["a: x [31m y"]);
}
#[test]
fn odd_files() {
    let (_d, home) = tree(&[("p/Taskfile.yml/", ""), ("p/justfile", "a:\n")]);
    let fifo = std::ffi::CString::new(home.join("p/Makefile").to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    std::fs::write(home.join("p/package.json"), format!("{{\"scripts\":{{\"a\":\"{}\"}}}}", "x".repeat(1 << 20))).unwrap();
    assert_eq!(commands(&home, "p"), ["just a"]);
    let many: String = (0..900).map(|i| format!("t{i}:\n")).collect();
    std::fs::write(home.join("p/justfile"), many).unwrap();
    assert_eq!(commands(&home, "p").len(), 500);
}
#[test]
fn search_and_recent() {
    let (_d, home) = tree(&[("p/package.json", r#"{"scripts":{"test:web":"jest","dev":"vite","web":"next dev"}}"#), ("p/Makefile", "dev-db:\n")]);
    let t = find_in(&home.join("p"), &home);
    let names = |q: &str, recent: &[String]| matching(&t, q, recent).into_iter().map(|i| t[i].name.as_str()).collect::<Vec<_>>();
    assert_eq!(names("", &[]), ["test:web", "dev", "web", "dev-db"]);
    let recent = [t[3].id.clone(), "otra".into(), t[2].id.clone()];
    assert_eq!(names(" ", &recent), ["dev-db", "web", "test:web", "dev"]);
    assert_eq!(names("DEV", &[]), ["dev", "dev-db", "web"]);
    assert_eq!(names("web", &[]), ["web", "test:web"]);
    assert_eq!(names("make dev", &[]), ["dev-db"]);
    assert!(names("zzz", &[]).is_empty());
}
/// Una receta por sistema, o una clave repetida, sale una vez.
#[test]
fn repeated_names() {
    assert_eq!(one("justfile", "[linux]\nabrir:\n  a\n[macos]\nabrir:\n  b\notra:\n"), ["abrir: ", "otra: "]);
    assert_eq!(one("package.json", r#"{"scripts":{"a":"1","b":"2","a":"3"}}"#), ["a: 1", "b: 2"]);
}

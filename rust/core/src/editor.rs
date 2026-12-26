//! Abre un archivo en el editor del usuario, en su línea y su columna. Sin shell: la ruta es siempre un argumento suelto.
use crate::git::command;
use crate::session::home;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Cómo se le dice la línea a cada editor.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    /// `--goto archivo:línea:columna`
    Goto,
    /// `archivo:línea:columna`
    Colons,
    /// `--line L --column C archivo`
    JetBrains,
    /// `--line L archivo`
    Xcode,
    /// `+call cursor(L,C)`
    Vim,
    /// `+L,C archivo`
    Nano,
    /// `+L:C archivo`
    Emacs,
}
use Style::*;
struct Editor {
    name: &'static str,
    /// Otros nombres de su ejecutable.
    also: &'static [&'static str],
    style: Style,
    /// Dentro de `/Applications`, por si no se instaló su orden.
    app: &'static str,
}
const fn e(name: &'static str, also: &'static [&'static str], style: Style, app: &'static str) -> Editor {
    Editor { name, also, style, app }
}
/// Por orden de preferencia para `auto`.
const EDITORS: &[Editor] = &[
    e("code", &["codium", "code-insiders"], Goto, "Visual Studio Code.app/Contents/Resources/app/bin/code"),
    e("cursor", &[], Goto, "Cursor.app/Contents/Resources/app/bin/cursor"),
    e("zed", &["zeditor", "zedit"], Colons, "Zed.app/Contents/MacOS/cli"),
    e("antigravity", &["antigravity-ide"], Goto, "Antigravity IDE.app/Contents/Resources/app/bin/antigravity-ide"),
    e("windsurf", &[], Goto, "Windsurf.app/Contents/Resources/app/bin/windsurf"),
    e("subl", &["sublime_text"], Colons, "Sublime Text.app/Contents/SharedSupport/bin/subl"),
    e("idea", &["idea.sh"], JetBrains, "IntelliJ IDEA.app/Contents/MacOS/idea"),
    e("webstorm", &[], JetBrains, "WebStorm.app/Contents/MacOS/webstorm"),
    e("pycharm", &[], JetBrains, "PyCharm.app/Contents/MacOS/pycharm"),
    e("rustrover", &[], JetBrains, "RustRover.app/Contents/MacOS/rustrover"),
    e("goland", &[], JetBrains, "GoLand.app/Contents/MacOS/goland"),
    e("phpstorm", &[], JetBrains, "PhpStorm.app/Contents/MacOS/phpstorm"),
    e("clion", &[], JetBrains, "CLion.app/Contents/MacOS/clion"),
    e("rubymine", &[], JetBrains, "RubyMine.app/Contents/MacOS/rubymine"),
    e("nvim", &[], Vim, ""),
    e("vim", &[], Vim, ""),
    e("vi", &[], Vim, ""),
    e("hx", &["helix"], Colons, ""),
    e("nano", &[], Nano, ""),
    e("micro", &[], Emacs, ""),
    e("emacs", &[], Emacs, ""),
    // En macOS, `xed` existe aunque no haya Xcode: solo si se pide.
    e("xed", &[], Xcode, ""),
];
/// Los que no tienen ventana propia.
const IN_TERMINAL: [&str; 8] = ["nvim", "vim", "vi", "hx", "helix", "nano", "micro", "emacs"];
const NOT_AUTO: [&str; 6] = ["vi", "hx", "nano", "micro", "emacs", "xed"];

fn base(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}
fn known(name: &str) -> Option<&'static Editor> {
    EDITORS.iter().find(|e| e.name == base(name) || e.also.contains(&base(name)))
}
/// Separa por espacios; las comillas simples y dobles los conservan. None si falta cerrar alguna.
fn words(s: &str) -> Option<Vec<String>> {
    let (mut out, mut word, mut quote) = (Vec::new(), None::<String>, None);
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => out.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    (quote.is_none() && !out.is_empty()).then_some(out)
}
/// Si `editor` se puede usar: `auto`, un editor conocido, o una orden con `{file}`.
pub fn is_valid(setting: &str) -> bool {
    match words(setting) {
        Some(w) if w.len() == 1 => setting == "auto" || known(&w[0]).is_some(),
        Some(w) => !w[0].contains('{') && w.iter().any(|a| a.contains("{file}")),
        None => false,
    }
}
fn expand(p: &str) -> String {
    p.strip_prefix("~/").map_or(p.into(), |r| format!("{}/{r}", home()))
}
/// Dónde está un programa. `login`: mirar también en el PATH del shell, que tarda la primera vez.
fn find(name: &str, login: bool) -> Option<String> {
    if name.contains('/') {
        return Some(expand(name)).filter(|p| Path::new(p).is_file());
    }
    let shell = || command::login_path().split(':').map(|d| format!("{d}/{name}")).find(|p| p.starts_with('/') && crate::session::is_executable(p) && Path::new(p).is_file());
    command::find(name).or_else(|| login.then(shell).flatten())
}
fn find_known(e: &Editor, login: bool) -> Option<String> {
    let app = || {
        let own = format!("{}/Applications", home());
        ["/Applications", &own].iter().map(|d| format!("{d}/{}", e.app)).find(|p| cfg!(target_os = "macos") && !e.app.is_empty() && Path::new(p).is_file())
    };
    // En macOS se prefiere la app: `code` puede ser de otro editor que imita a VS Code.
    app().or_else(|| std::iter::once(&e.name).chain(e.also).find_map(|n| find(n, login)))
}
fn arguments(style: Style, name: &str, file: &str, line: Option<usize>, column: Option<usize>) -> Vec<String> {
    let Some(l) = line else { return vec![file.into()] };
    let c = column.unwrap_or(1);
    let s = String::from;
    match style {
        Goto => vec![s("--goto"), format!("{file}:{l}:{c}")],
        Colons => vec![format!("{file}:{l}:{c}")],
        JetBrains => vec![s("--line"), l.to_string(), s("--column"), c.to_string(), s(file)],
        Xcode => vec![s("--line"), l.to_string(), s(file)],
        Vim => vec![format!("+call cursor({l},{c})"), s(file)],
        Nano => vec![format!("+{l},{c}"), s(file)],
        Emacs if name == "emacs" => vec![s("-nw"), format!("+{l}:{c}"), s(file)],
        Emacs => vec![format!("+{l}:{c}"), s(file)],
    }
}
/// Orden completa y si necesita un terminal.
pub(crate) fn plan(setting: &str, file: &str, line: Option<usize>, column: Option<usize>) -> Result<(Vec<String>, bool), String> {
    let with = |program: String, e: &Editor| {
        let mut v = vec![program];
        v.extend(arguments(e.style, e.name, file, line, column));
        (v, IN_TERMINAL.contains(&e.name))
    };
    if setting == "auto" {
        let auto = || EDITORS.iter().filter(|e| !NOT_AUTO.contains(&e.name));
        // Primero sin preguntar al shell.
        let found = [false, true].into_iter().find_map(|login| auto().find_map(|e| Some(with(find_known(e, login)?, e))));
        return found.ok_or_else(|| "No hay ningún editor conocido instalado. Pon el tuyo en la configuración, con `editor`.".into());
    }
    let missing = |n: &str| format!("No se encuentra el editor «{n}». Se cambia en la configuración, con `editor`.");
    let w = words(setting).filter(|_| is_valid(setting)).ok_or_else(|| missing(setting))?;
    if let (1, Some(e)) = (w.len(), known(&w[0])) {
        let program = if w[0].contains('/') { find(&w[0], false) } else { find(&w[0], false).filter(|_| w[0] != e.name).or_else(|| find_known(e, true)) };
        return program.map(|p| with(p, e)).ok_or_else(|| missing(&w[0]));
    }
    let program = find(&w[0], true).ok_or_else(|| missing(&w[0]))?;
    let (l, c) = (line.unwrap_or(1).to_string(), column.unwrap_or(1).to_string());
    // La ruta, la última: lo que lleve dentro no se vuelve a sustituir.
    let args = w[1..].iter().map(|a| a.replace("{line}", &l).replace("{column}", &c).replace("{file}", file));
    Ok((std::iter::once(program).chain(args).collect(), IN_TERMINAL.contains(&base(&w[0]))))
}
/// Lo abre. `Some`: la orden que hay que ejecutar en un panel nuevo, porque el editor es de terminal. No llamar en el hilo de la interfaz.
pub fn open(setting: &str, file: &str, line: Option<usize>, column: Option<usize>) -> Result<Option<Vec<String>>, String> {
    let (command, in_terminal) = plan(setting, file, line, column)?;
    if in_terminal {
        // Sus complementos necesitan el PATH del shell, que una app gráfica no hereda.
        let env = ["/usr/bin/env".to_string(), format!("PATH={}", command::login_path())];
        return Ok(Some(env.into_iter().chain(command).collect()));
    }
    launch(&command).map(|_| None)
}
/// Algunos editores no terminan hasta que se cierran: solo se espera lo justo para saber si fallan al arrancar.
fn launch(v: &[String]) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let name = base(&v[0]).to_string();
    let mut c = Command::new(&v[0]);
    c.args(&v[1..]).current_dir("/").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Lanzado desde el terminal de otro editor, `code` creería estar dentro de él.
    for k in ["ELECTRON_RUN_AS_NODE", "VSCODE_IPC_HOOK_CLI", "ANTTERM_KEY", "ANTTERM_ENV", "ANTTERM_ZDOTDIR"] {
        c.env_remove(k);
    }
    // Sesión propia: sigue abierto al cerrar antTerm.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = c.spawn().map_err(|e| format!("No se pudo abrir «{name}»: {e}"))?;
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(s)) => return Err(format!("«{name}» no pudo abrir el archivo ({s}).")),
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("No se pudo abrir «{name}»: {e}")),
        }
    }
    // Se recoge cuando acabe.
    let _ = std::thread::Builder::new().name("editor".into()).spawn(move || child.wait());
    Ok(())
}

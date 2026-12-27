//! Un proceso en un PTY conectado a un `Terminal`. Lee y escribe en hilos propios.
use crate::t;
use crate::branches::Branches;
use crate::cards::CardState;
use crate::git::head;
use crate::input::KeyInput;
use crate::places::{self, FilePlace};
use crate::shell;
use crate::terminal::{Event, Terminal};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub struct SessionOptions {
    pub command: Option<Vec<String>>,
    pub directory: Option<String>,
    pub environment: HashMap<String, String>,
    pub cols: usize,
    pub rows: usize,
    pub scrollback: usize,
    /// Tarjetas de comandos. Solo sin `command` y si el shell es compatible.
    pub cards: bool,
    /// Contenido de una sesión anterior y la nota que va debajo.
    pub restore: Option<(String, String)>,
}
impl Default for SessionOptions {
    fn default() -> Self {
        SessionOptions { command: None, directory: None, environment: HashMap::new(), cols: 80, rows: 24, scrollback: 10_000, cards: false, restore: None }
    }
}

/// Avisos de la sesión; llegan desde el hilo lector.
pub trait SessionHandler: Send + 'static {
    fn output(&self) {}
    fn event(&self, _e: Event) {}
    fn exit(&self, _code: i32) {}
}

/// Principio de un pegado delimitado.
const PASTE: &[u8] = b"\x1b[200~";

pub struct Session {
    terminal: Mutex<Terminal>,
    /// Hilos de interfaz esperando el cerrojo: el lector les cede el paso.
    waiting: AtomicUsize,
    fd: OwnedFd,
    pid: libc::pid_t,
    /// true cuando el proceso ya se recogió y su pid puede reutilizarse.
    reaped: Mutex<bool>,
    /// Mientras el proceso no ha entrado en su carpeta: un aviso que se cierra al entrar, y cuál es.
    starting: Mutex<Option<(OwnedFd, String)>>,
    closed: AtomicBool,
    used: AtomicBool,
    /// Veces que llegó salida y que escribió el usuario.
    reads: AtomicUsize,
    typed: AtomicUsize,
    writer: Mutex<Option<Sender<Vec<u8>>>>,
    /// Lo pendiente de escribir, hasta que `run` lanza el hilo que lo envía.
    pending: Mutex<Option<Receiver<Vec<u8>>>>,
}

pub fn home() -> String {
    std::env::var("HOME").ok().filter(|h| !h.is_empty()).unwrap_or_else(|| "/".into())
}
pub(crate) fn is_executable(p: &str) -> bool {
    CString::new(p).is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 })
}
pub fn login_shell() -> String {
    // getpwuid no es reentrante: se consulta una sola vez.
    static SHELL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SHELL
        .get_or_init(|| {
            let found = unsafe {
                let pw = libc::getpwuid(libc::getuid());
                if pw.is_null() || (*pw).pw_shell.is_null() {
                    None
                } else {
                    Some(CStr::from_ptr((*pw).pw_shell).to_string_lossy().into_owned())
                }
            };
            found.into_iter().chain(["/bin/zsh".into(), "/bin/bash".into()]).find(|s| is_executable(s)).unwrap_or("/bin/sh".into())
        })
        .clone()
}

pub fn child_environment() -> HashMap<String, String> {
    let mut env: HashMap<String, String> =
        std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
    for k in [
        "TERM_SESSION_ID", "COLUMNS", "LINES", "TERMCAP", "ITERM_SESSION_ID", "TERMINFO", "SHLVL", "NO_COLOR", "__CFBundleIdentifier",
        "GHOSTTY_RESOURCES_DIR", "GHOSTTY_BIN_DIR", "GHOSTTY_SHELL_FEATURES", "VTE_VERSION", "WINDOWID", "KITTY_WINDOW_ID",
        "DESKTOP_STARTUP_ID", "XDG_ACTIVATION_TOKEN", "ANTTERM_KEY", "ANTTERM_ENV", "ANTTERM_ZDOTDIR",
        "ANTTERM_LANGUAGE",
    ] {
        env.remove(k);
    }
    env.insert("TERM".into(), "xterm-256color".into());
    env.insert("COLORTERM".into(), "truecolor".into());
    env.insert("TERM_PROGRAM".into(), "antTerm".into());
    env.insert("TERM_PROGRAM_VERSION".into(), crate::VERSION.into());
    env.insert("SHELL".into(), login_shell());
    if !["LC_ALL", "LC_CTYPE", "LANG"].iter().any(|k| env.contains_key(*k)) {
        env.insert("LANG".into(), if cfg!(target_os = "macos") { "en_US.UTF-8" } else { "C.UTF-8" }.into());
    }
    env
}

fn winsize(rows: usize, cols: usize, cell: (usize, usize)) -> libc::winsize {
    let c = |v: usize| v.min(u16::MAX as usize) as u16;
    libc::winsize { ws_row: c(rows), ws_col: c(cols), ws_xpixel: c(cols * cell.0), ws_ypixel: c(rows * cell.1) }
}

/// Crea el PTY y ejecuta el programa; si no puede, el hijo escribe `failure`, que llega hecho. Entre `fork` y `execve` solo hay llamadas async-signal-safe.
fn spawn(path: &CStr, argv: &[CString], env: &[CString], dir: &CStr, ws: libc::winsize, failure: &[u8]) -> io::Result<(libc::pid_t, OwnedFd)> {
    let ptrs = |v: &[CString]| v.iter().map(|s| s.as_ptr()).chain([std::ptr::null()]).collect::<Vec<_>>();
    let (argv, envp) = (ptrs(argv), ptrs(env));
    let maxfd = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) }.clamp(256, 4096) as i32;
    let mut master = -1;
    let mut ws = ws;
    unsafe {
        let pid = libc::forkpty(&mut master, std::ptr::null_mut(), std::ptr::null_mut(), &mut ws);
        if pid < 0 {
            return Err(io::Error::last_os_error());
        }
        if pid == 0 {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &mut t) == 0 {
                t.c_iflag |= libc::IUTF8;
                libc::tcsetattr(0, libc::TCSANOW, &t);
            }
            for s in 1..32 {
                libc::signal(s, libc::SIG_DFL);
            }
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
            // Antes de cerrar los descriptores: uno avisa de que ya está en su carpeta.
            libc::chdir(dir.as_ptr());
            for fd in 3..maxfd {
                libc::close(fd);
            }
            libc::execve(path.as_ptr(), argv.as_ptr(), envp.as_ptr());
            libc::write(2, failure.as_ptr().cast(), failure.len());
            libc::_exit(127);
        }
        libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(master, libc::F_SETFL, libc::fcntl(master, libc::F_GETFL) | libc::O_NONBLOCK);
        Ok((pid, OwnedFd::from_raw_fd(master)))
    }
}

/// Espera datos o espacio; devuelve los eventos de cada descriptor.
fn poll<const N: usize>(fds: [(RawFd, i16); N], ms: i32) -> [i16; N] {
    let mut p = fds.map(|(fd, events)| libc::pollfd { fd, events, revents: 0 });
    unsafe { libc::poll(p.as_mut_ptr(), N as _, ms) };
    p.map(|p| p.revents)
}

impl Session {
    pub fn start(o: SessionOptions, handler: impl SessionHandler, configure: impl FnOnce(&mut Terminal)) -> io::Result<Arc<Session>> {
        let s = Self::open(o, configure)?;
        s.run(handler)?;
        Ok(s)
    }

    /// Crea el proceso sin leer todavía su salida; `run` empieza a atenderlo.
    pub fn open(o: SessionOptions, configure: impl FnOnce(&mut Terminal)) -> io::Result<Arc<Session>> {
        let mut terminal = Terminal::new(o.cols, o.rows, o.scrollback);
        configure(&mut terminal);
        // Antes de las tarjetas: lo anterior queda fuera de ellas.
        if let Some((text, note)) = &o.restore {
            terminal.restore(text, note)
        }

        // Sin comando: shell de inicio de sesión (argv[0] con guion).
        let shell = login_shell();
        let mut env = child_environment();
        env.extend(o.environment);
        let launch = if o.cards && o.command.is_none() { shell::integrate(&shell, &env, &shell::cache_dir(&env)) } else { None };
        let args = match launch {
            Some(l) => {
                env.extend(l.env);
                terminal.enable_cards(l.key);
                [vec![l.argv0], l.args].concat()
            }
            None => o.command.unwrap_or_else(|| vec![format!("-{}", shell.rsplit('/').next().unwrap_or("sh"))]),
        };
        let path = if args[0].starts_with('-') { shell } else { args[0].clone() };
        let c = |s: String| CString::new(s).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput));
        let argv = args.into_iter().map(c).collect::<io::Result<Vec<_>>>()?;
        let envp = env.into_iter().map(|(k, v)| c(format!("{k}={v}"))).collect::<io::Result<Vec<_>>>()?;
        let ws = winsize(o.rows, o.cols, terminal.cell_pixels);
        let failure = format!("{}\r\n", t!("shell.failed"));
        let directory = o.directory.unwrap_or_else(home);
        let (entered, entering) = pipe()?;
        let (pid, fd) = spawn(&c(path)?, &argv, &envp, &c(directory.clone())?, ws, failure.as_bytes())?;
        drop(entering);

        let (tx, rx) = channel::<Vec<u8>>();
        Ok(Arc::new(Session {
            terminal: Mutex::new(terminal), waiting: AtomicUsize::new(0), fd, pid, reaped: Mutex::new(false),
            starting: Mutex::new(Some((entered, directory))), closed: AtomicBool::new(false), used: AtomicBool::new(false), reads: AtomicUsize::new(0), typed: AtomicUsize::new(0), writer: Mutex::new(Some(tx)),
            pending: Mutex::new(Some(rx)),
        }))
    }

    /// Lanza los hilos de lectura, escritura y espera. Se llama una sola vez.
    pub fn run(self: &Arc<Self>, handler: impl SessionHandler) -> io::Result<()> {
        self.run_with(handler, head::current)
    }
    /// `lookup` busca la rama de una carpeta; las pruebas ponen la suya.
    pub(crate) fn run_with(
        self: &Arc<Self>, handler: impl SessionHandler, lookup: impl Fn(&Path) -> Option<String> + Send + 'static,
    ) -> io::Result<()> {
        let rx = self.pending.lock().unwrap().take().ok_or(io::ErrorKind::AlreadyExists)?;
        // En Linux un proceso en segundo plano puede retener el PTY tras salir el shell:
        // el lector termina cuando este hilo avisa, sin esperar a un EOF que quizá no llegue.
        let (exit_r, exit_w) = pipe()?;
        let (exit_tx, exit_rx) = channel();
        let me = self.clone();
        std::thread::Builder::new().name("pty-espera".into()).spawn(move || {
            let code = me.wait_child();
            let _ = exit_tx.send(code);
            drop(exit_w)
        })?;
        let me = self.clone();
        std::thread::Builder::new().name("pty-escritura".into()).spawn(move || {
            for bytes in rx {
                me.write_all(&bytes)
            }
        })?;
        let me = self.clone();
        std::thread::Builder::new().name("pty-lectura".into()).spawn(move || {
            #[cfg(target_os = "macos")]
            unsafe {
                // Lo que se ve en pantalla depende de este hilo: misma prioridad que la interfaz.
                libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
            }
            me.read_loop(&handler, exit_r.as_raw_fd(), lookup);
            let code = exit_rx.recv().unwrap_or(-1);
            me.with(|t| t.finish_cards());
            me.closed.store(true, Ordering::SeqCst);
            me.writer.lock().unwrap().take();
            handler.exit(code)
        })?;
        Ok(())
    }

    pub fn pid(&self) -> i32 {
        self.pid
    }

    pub fn lock(&self) -> MutexGuard<'_, Terminal> {
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let t = self.terminal.lock().unwrap();
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        t
    }
    pub fn with<T>(&self, body: impl FnOnce(&mut Terminal) -> T) -> T {
        body(&mut self.lock())
    }

    fn read_loop(&self, h: &impl SessionHandler, exited: RawFd, lookup: impl Fn(&Path) -> Option<String> + Send + 'static) {
        let mut branches = Branches::new(move |d: &String| lookup(Path::new(d)));
        let mut errors = Branches::new(|v: &Vec<FilePlace>| places::errors(v, None).len());
        let mut buf = vec![0u8; 1 << 16];
        let mut deadline: Option<Instant> = None;
        // Falta mirar si el shell se quedó esperando sin avisar del final del comando.
        let mut check = false;
        loop {
            // Tras la salida: se vacía lo pendiente, como mucho un segundo.
            let [data, exit, found, counted] = match deadline {
                None => poll([(self.fd.as_raw_fd(), libc::POLLIN), (exited, libc::POLLIN), (branches.fd(), libc::POLLIN), (errors.fd(), libc::POLLIN)], if check { 100 } else { -1 }),
                Some(d) if Instant::now() > d => return,
                Some(_) => poll([(self.fd.as_raw_fd(), libc::POLLIN), (-1, 0), (-1, 0), (-1, 0)], 30),
            };
            if exit != 0 {
                deadline = Some(Instant::now() + Duration::from_secs(1))
            }
            if found != 0 {
                let v = branches.found();
                // Sin `any`: hay que guardarlas todas.
                let changed = self.with(|t| v.into_iter().fold(false, |any, ((id, dir), b)| t.set_branch(id, &dir, b) || any));
                if changed {
                    h.output()
                }
            }
            if counted != 0 {
                let v = errors.found();
                if self.with(|t| v.into_iter().fold(false, |any, ((id, _), n)| t.set_errors(id, n) || any)) {
                    h.output()
                }
            }
            if data == 0 {
                if std::mem::take(&mut check) && self.shell_reads() && self.with(|t| t.shell_idle()) {
                    h.output()
                }
                if deadline.is_some() && exit == 0 {
                    return;
                }
                continue;
            }
            let n = unsafe { libc::read(self.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n < 0 {
                match io::Error::last_os_error().raw_os_error() {
                    Some(libc::EINTR | libc::EAGAIN) => continue,
                    _ => return, // EIO: se cerró el otro extremo
                }
            }
            if n == 0 {
                return;
            }
            self.reads.fetch_add(1, Ordering::Relaxed);
            // Reparto justo: la interfaz no espera indefinidamente durante una avalancha de salida.
            while self.waiting.load(Ordering::SeqCst) > 0 {
                std::thread::yield_now()
            }
            let (events, responses, lookups, failed, running) = {
                let mut t = self.terminal.lock().unwrap();
                t.feed(&buf[..n as usize]);
                (t.take_events(), t.take_responses(), t.take_lookups(), t.take_failed(), t.is_running())
            };
            check = running;
            self.queue(responses);
            branches.request(lookups);
            errors.request(failed);
            for e in events {
                h.event(e)
            }
            h.output()
        }
    }

    fn wait_child(&self) -> i32 {
        unsafe {
            // Espera sin recoger, para que nadie envíe señales a un pid ya reutilizado.
            let mut info: libc::siginfo_t = std::mem::zeroed();
            while libc::waitid(libc::P_PID, self.pid as _, &mut info, libc::WEXITED | libc::WNOWAIT) < 0
                && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted
            {}
            let mut reaped = self.reaped.lock().unwrap();
            let mut status = 0;
            while libc::waitpid(self.pid, &mut status, 0) < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {}
            *reaped = true;
            if libc::WIFEXITED(status) {
                libc::WEXITSTATUS(status)
            } else if libc::WIFSIGNALED(status) {
                128 + libc::WTERMSIG(status)
            } else {
                -1
            }
        }
    }

    /// Envía lo que hace el usuario.
    pub fn write(&self, bytes: Vec<u8>) {
        // Intro; en el protocolo Kitty puede ir como tecla.
        if bytes.contains(&b'\r') || bytes.starts_with(b"\x1b[13u") {
            self.used.store(true, Ordering::Relaxed)
        }
        // Ni el foco ni el ratón son teclas.
        if !bytes.starts_with(b"\x1b") || bytes.starts_with(PASTE) {
            self.typed.fetch_add(1, Ordering::Relaxed);
        }
        self.queue(bytes)
    }
    /// El usuario ejecutó algo.
    pub fn used(&self) -> bool {
        self.used.load(Ordering::Relaxed)
    }
    fn queue(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            if let Some(tx) = &*self.writer.lock().unwrap() {
                let _ = tx.send(bytes);
            }
        }
    }
    fn write_all(&self, mut b: &[u8]) {
        while !b.is_empty() && !self.closed.load(Ordering::SeqCst) {
            let n = unsafe { libc::write(self.fd.as_raw_fd(), b.as_ptr().cast(), b.len()) };
            if n >= 0 {
                b = &b[n as usize..];
                continue;
            }
            match io::Error::last_os_error().raw_os_error() {
                Some(libc::EINTR) => {}
                Some(libc::EAGAIN) => {
                    poll([(self.fd.as_raw_fd(), libc::POLLOUT)], 100);
                }
                _ => return,
            }
        }
    }
    pub fn send(&self, key: &KeyInput) {
        self.write(self.with(|t| t.encode(key)))
    }
    pub fn paste(&self, text: &str) {
        self.write(self.with(|t| t.encode_paste(text)))
    }

    /// Escribe el comando si el prompt está vacío, y lo ejecuta con `run`. Devuelve si lo hizo.
    pub fn run_here(&self, command: &str, run: bool) -> bool {
        self.run_if(command, run, |t| t.prompt_is_empty())
    }
    /// Se comprueba y se prepara con el mismo cerrojo: el programa puede cambiar de modo entre medias.
    fn run_if(&self, command: &str, run: bool, ready: impl FnOnce(&Terminal) -> bool) -> bool {
        if self.closed.load(Ordering::SeqCst) {
            return false;
        }
        let bytes = self.with(|t| {
            ready(t).then(|| {
                t.scroll_to_bottom();
                t.selection = None;
                t.encode_paste(command)
            })
        });
        let Some(mut b) = bytes else { return false };
        if run {
            b.push(b'\r')
        }
        self.write(b);
        true
    }
    /// Lo mismo en un shell recién abierto, cuando enseñe su prompt, y desde `directory` aunque el arranque vaya a otra. No
    /// contesta a lo que pregunte al arrancar; si el usuario ejecuta o escribe algo antes en el prompt, se olvida.
    pub fn run_when_ready(self: &Arc<Self>, command: String, run: bool, directory: &str) {
        let (me, start) = (Arc::downgrade(self), Instant::now());
        let away = format!("cd {} && {command}", crate::tasks::quote(directory));
        let directory = directory.to_string();
        let _ = std::thread::Builder::new().name("pty-tarea".into()).spawn(move || {
            let (mut reads, mut quiet) = (0, Instant::now());
            while start.elapsed() < Duration::from_secs(60) {
                std::thread::sleep(Duration::from_millis(30));
                let Some(s) = me.upgrade().filter(|s| !s.closed.load(Ordering::SeqCst)) else { return };
                let now = s.reads.load(Ordering::Relaxed);
                if now != reads {
                    (reads, quiet) = (now, Instant::now())
                }
                let quiet = quiet.elapsed().as_millis();
                let untouched = s.typed.load(Ordering::Relaxed) == 0;
                let (cards, ran, waiting, empty, edits) = s.with(|t| {
                    let last = t.cards().next_back();
                    let waiting = last.is_some_and(|c| c.state == CardState::Writing && c.input.is_some());
                    let ran = t.cards().any(|c| c.command.is_some() || c.state == CardState::Running);
                    (t.has_cards(), ran, waiting, t.prompt_is_empty(), t.modes().bracketed_paste)
                });
                // Con tarjetas, lo tecleado sin prompt pudo ser la respuesta a una pregunta.
                if ran || !untouched && (!cards || waiting && !empty) {
                    return;
                }
                if !s.shell_reads() {
                    continue;
                }
                let command = if s.working_directory().is_some_and(|d| d == directory) { &command } else { &away };
                let done = if cards {
                    // Lo tecleado antes puede tardar en aparecer. Con algo raro detrás del prompt, sin ejecutar.
                    (untouched || quiet >= 300) && s.run_here(command, run) || waiting && untouched && quiet >= 1000 && s.run_if(command, false, |_| true)
                } else {
                    // Sin este aviso no se distingue un prompt de una pregunta, y el `read` de fish también lo envía.
                    let fish = process_name(s.pid).is_none_or(|n| n.trim_start_matches('-') == "fish");
                    edits && !fish && quiet >= 300 && s.run_if(command, run, |t| t.modes().bracketed_paste)
                };
                if done {
                    return;
                }
            }
        });
    }

    pub fn resize(&self, cols: usize, rows: usize, cell: (usize, usize)) {
        let out = self.with(|t| {
            t.cell_pixels = cell;
            t.resize(cols, rows);
            t.take_responses()
        });
        let ws = winsize(rows, cols, cell);
        unsafe { libc::ioctl(self.fd.as_raw_fd(), libc::TIOCSWINSZ as _, &ws) };
        self.queue(out)
    }

    fn foreground(&self) -> Option<libc::pid_t> {
        if self.closed.load(Ordering::SeqCst) {
            return None;
        }
        Some(unsafe { libc::tcgetpgrp(self.fd.as_raw_fd()) }).filter(|p| *p > 0)
    }
    /// Hay un programa en primer plano distinto del shell.
    pub fn is_busy(&self) -> bool {
        self.foreground().is_some_and(|p| p != self.pid)
    }
    /// El propio shell está leyendo teclas: al ejecutar un programa u orden, el terminal vuelve al modo normal.
    fn shell_reads(&self) -> bool {
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        self.foreground() == Some(self.pid) && unsafe { libc::tcgetattr(self.fd.as_raw_fd(), &mut t) } == 0 && t.c_lflag & libc::ICANON == 0
    }
    /// La del proceso. Recién creado aún está en la nuestra: hasta que entra en la suya, la que se pidió.
    pub fn working_directory(&self) -> Option<String> {
        let mut starting = self.starting.lock().unwrap();
        if let Some((entered, directory)) = &*starting {
            if poll([(entered.as_raw_fd(), libc::POLLIN)], 0) == [0] {
                return Some(directory.clone());
            }
            starting.take();
        }
        drop(starting);
        let reaped = self.reaped.lock().unwrap();
        if *reaped { None } else { process_cwd(self.pid) }
    }
    pub fn foreground_name(&self) -> Option<String> {
        self.foreground().and_then(process_name)
    }

    /// Cierra como lo haría una ventana de terminal: SIGHUP, y SIGKILL si se resiste.
    pub fn terminate(self: &Arc<Self>) {
        self.signal(libc::SIGHUP);
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            if let Some(s) = me.upgrade() {
                s.signal(libc::SIGKILL)
            }
        });
    }
    fn signal(&self, sig: i32) {
        let reaped = self.reaped.lock().unwrap();
        if *reaped {
            return;
        }
        if let Some(fg) = self.foreground().filter(|p| *p != self.pid) {
            unsafe { libc::killpg(fg, sig) };
        }
        unsafe { libc::killpg(self.pid, sig) };
    }
}

fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut p = [0; 2];
    unsafe {
        if libc::pipe(p.as_mut_ptr()) < 0 {
            return Err(io::Error::last_os_error());
        }
        for fd in p {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        Ok((OwnedFd::from_raw_fd(p[0]), OwnedFd::from_raw_fd(p[1])))
    }
}

#[cfg(target_os = "linux")]
fn process_cwd(pid: i32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?.into_os_string().into_string().ok()
}
#[cfg(target_os = "linux")]
fn process_name(pid: i32) -> Option<String> {
    Some(std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?.trim_end().into())
}
#[cfg(target_os = "macos")]
fn process_cwd(pid: i32) -> Option<String> {
    unsafe {
        let mut i: libc::proc_vnodepathinfo = std::mem::zeroed();
        let size = std::mem::size_of_val(&i) as i32;
        if libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, (&mut i as *mut libc::proc_vnodepathinfo).cast(), size) < size {
            return None;
        }
        Some(CStr::from_ptr(i.pvi_cdir.vip_path.as_ptr().cast()).to_string_lossy().into_owned())
    }
}
#[cfg(target_os = "macos")]
fn process_name(pid: i32) -> Option<String> {
    let mut b = [0u8; 256];
    let n = unsafe { libc::proc_name(pid, b.as_mut_ptr().cast(), b.len() as u32) };
    (n > 0).then(|| String::from_utf8_lossy(&b[..n as usize]).into_owned())
}

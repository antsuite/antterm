# antTerm

**English** · [Español](README.es.md)

A native terminal for macOS and Linux. It starts your real shell in a PTY and interprets its output with its own VT emulator.

| | macOS | Linux |
|---|---|---|
| Interface | AppKit, SwiftUI, and Metal | GTK 4 (Wayland or X11) |
| Engine | Rust (`rust/core`) | The same |
| Interface code | `Sources/` | `rust/linux` |

**[Download and try it](https://antsuite.github.io/antterm/en/)** · [Report a bug](https://github.com/antsuite/antterm/issues/new?template=bug.yml)

What follows describes the macOS app; [antTerm on Linux](#antterm-on-linux) covers what’s different. [Ghostty](https://ghostty.org/docs) was a reference for the interface and public documentation; none of its code was copied.

## Why Rust and Swift

- **Engine in Rust:** the emulator, PTY, configuration, and Git are written once for both systems. In our measurements it was generally as fast as the previous Swift engine or faster.
- **macOS interface in Swift:** direct access to AppKit, Metal, and CoreText, with dead keys/IME and menus without layers in between.

## Install with Homebrew (macOS 14 or later)

The antSuite tap lives in this repository. It currently distributes unnotarized preview builds.

```sh
brew tap antsuite/tap https://github.com/antsuite/antterm.git
brew install --cask antsuite/tap/antterm
```

```sh
brew upgrade --cask antterm
```

## Check for updates (in development)

Choose **Check for Updates…** (`check_updates`) from the application menu or command palette. This manual check uses curl to read the preview channel on GitHub Pages. It sends neither your history nor the installed version. You can open the release page without closing your session. On Linux this check requires curl.

[Distribution, channels and Homebrew setup (Spanish)](docs/distribucion.md).

Set `update-check = true` to check on startup and while running, at most once every 24 hours. This is off by default. Background network failures are silent. The app never installs updates or restarts sessions.

## Build and run

Requirements: macOS 14 or later, a Mac with Metal, the Command Line Tools with Swift 6 (Xcode isn’t needed), and Rust with Cargo (tested with 1.90). The engine’s only external dependency on Mac is the `libc` crate; if you don’t have it yet, download it once:

```bash
cargo fetch --locked --manifest-path rust/ffi/Cargo.toml
```

Everything else builds offline:

```bash
Tools/build.sh
```

```bash
open build/antTerm.app
```

`build/antTerm.app` is a link: the app is kept in `~/Library/Developer/antTerm`, because iCloud invalidates the signature of apps stored in Documents or on the Desktop.

The signature is ad hoc: it works for this Mac, not for distributing the app. The scripts use `--build-system native` because SwiftPM 6.4’s default build system failed here without the full Xcode; SwiftPM warns that this option is deprecated.

## Features

- **Terminal:** PTY with a login shell, incremental UTF-8, 16/256/24-bit color, SGR styles (including curly and colored underlines), alternate screen, regions and margins, tab stops, and DEC graphics.
- **Unicode:** wide characters, combining accents, ZWJ emoji, flags, and skin tones. Box drawing, blocks, braille, and Powerline are drawn to fit.
- **Interactive programs:** mouse (X10, 1000/1002/1003, SGR, pixels), bracketed paste, focus, synchronized output, Kitty keyboard protocol (partial), OSC 8 hyperlinks, OSC 4/10/11/12 colors, and OSC 52 copy.
- **Scrollback:** 10,000 lines by default, reflow when the width changes, and search.
- **Interface:** windows, [tabs](#tabs) you can group, pin, color, and rename, a [history](#history) to reopen what you closed, [notifications](#notifications) when a long command finishes, [file paths](#clickable-errors) that open in your editor, nested and resizable splits, pane zoom, file dragging, copy/paste, and selection by word, line, or rectangle (⌥).

### Command cards

Each command and its output form a card. When you run it, the prompt gives way to a header with the folder, the Git branch, how it ended, and how long it took. Failed ones get a red border and the text “Error N”. You still type at your shell’s prompt, with your theme, completion, command history, and plugins.

- **With the mouse:** hovering over a card shows “Copy command”, “Copy output”, and “Repeat”. The context menu offers the same plus “Copy all”.
- **With the keyboard:** ⌘↑ and ⌘↓ select the previous or next card, and ⌘C copies its output. Escape, or typing, clears the selection. In the classic view and in full-screen programs such as vim, ⌘↑ and ⌘↓ go to the program.
- **Repeat** only types the command; you press Return. It’s available when the prompt is empty and nothing is running.

To go back to the classic view, set `command-cards = false`. Open panes change when you reload the configuration; those opened without cards stay without them even if you turn them on later.

| Shell | Cards | Tested with |
|---|---|---|
| zsh | Yes | 5.9 on macOS, with oh-my-zsh (agnoster and robbyrussell), and Debian’s 5.9 |
| bash 4.4 or later | Yes | 5.2 on Linux |
| fish 4 | Yes | 4.0.2 on Linux; not tested on macOS or with 4.1 or later |
| macOS `/bin/bash` (3.2), fish before 4, and all others | No: classic view | |

antTerm doesn’t modify your files. It saves a script of its own in its cache folder and uses it to start the shell, which loads your configuration as usual: zsh with `ZDOTDIR`, bash with `--posix` and `ENV`, and fish with `--init-command`. The programs you run don’t see those settings. You also get the classic view if you set `command` in the configuration or open a specific program.

**Good to know**

- SSH, tmux, or a shell opened inside another one are a single card until they finish.
- `exec zsh` (or `bash`, or `fish`) leaves that pane without cards. To load your configuration again, use `source` with its file or open another pane.
- Powerlevel10k, Starship, direnv, zoxide, and atuin haven’t been tested. With a theme that rebuilds the prompt its own way, some command may have no card or everything may show in the classic view.
- “Copy output” is disabled if part of the output may be missing. “Repeat” and “Copy command” are disabled if it isn’t certain what was run.
- In zsh, a `DEBUG` trap switches that pane to the classic view, because it would fire with every line of antTerm’s. If you set it mid-session, the change arrives at the next prompt, and cards don’t come back until you open another pane.
- A line canceled with Ctrl+C is hidden, unless it took up several lines.
- If looking up the branch hangs, for example on a network drive, the following cards in that pane don’t show it.

In bash, also:

- “Repeat” and “Copy command” need the command to be in bash’s history. They’re unavailable, for example, for commands that start with a space under `HISTCONTROL=ignorespace` or `ignoreboth`, those skipped by `HISTIGNORE`, and several lines pasted at once. “Copy output” works the same.
- If your startup files set a `DEBUG` trap, the classic view is used. Some tools install one without telling you.
- With `PROMPT_COMMAND`, what it writes counts as output of the previous command, and its time as duration. If a command ends without a newline (`printf`, `curl`), its output can’t be copied and the next one has no card.
- antTerm’s part goes at the end of `PROMPT_COMMAND`. If your configuration checks the whole variable, or how it ends, before adding something, it will add it again when reloaded.
- Reloading files that change `PS1` and `PROMPT_COMMAND` leaves one command without a card, or the classic view if the variable is exported or there’s a `DEBUG` trap.
- `read -e` closes its card early, and in zsh so does `vared`. With `shopt -u promptvars`, antTerm text shows in the prompt.
- If you turn off bracketed paste (`enable-bracketed-paste off`), rare cases can go wrong: output missing its last line without a warning, or a card that keeps running after you reload the configuration.

In fish, also:

- A command suspended with Ctrl+Z shows as finished, because fish doesn’t treat it as an error.
- Cards depend on the marks fish 4 sends on its own when drawing the prompt. If a version doesn’t send them, the classic view is used.
- “Repeat” can stay disabled at a prompt whose last line changes while it’s on screen, such as those that query Git separately. It comes back with the first one that doesn’t change.
- What your functions for the `fish_prompt` and `fish_postexec` events write counts as output of the previous command.

### Clickable errors

File paths written by compilers, linters, and tests take you to their line in your editor.

- **With the mouse:** while you hold ⌘, the path under the pointer is underlined if the file exists, and a click opens it. The context menu offers “Open in editor”, “Copy path”, and “Show in Finder”.
- **With the keyboard:** ⌘E and ⌘⇧E step through the errors in the selected card or, if there’s none, in the last failed command that has any. Return opens the highlighted one; Escape, or typing, leaves it. Each line of code appears once, and those in dependencies (`node_modules`, `site-packages`, Cargo, Go) are skipped, though you can open them with a click.
- The header of a failed command says how many places it points to: “Error 1 · 3 locations”.

It recognizes `path:42:7`, `path:42`, `path(42,7)`, `File "path", line 42`, `file://` links, and the output of ESLint, which puts the path above its errors. Relative paths are looked up from the folder where the command ran upward, to the root of the repository. Those with spaces, only in quotes.

Choose the editor with `editor`:

| Value | What it does |
|---|---|
| `auto` | The default. The first one installed: VS Code, Cursor, Zed, Antigravity, Windsurf, Sublime Text, a JetBrains one, Neovim, or Vim |
| `code`, `cursor`, `zed`, `subl`, `idea`, `nvim`, `vim`… | That editor |
| `my-editor +{line} {file}` | Your command, with `{file}`, `{line}`, and `{column}` |

Terminal editors open in a pane on the right, in the command’s folder. No shell is involved: the path reaches the editor as a single argument. Nothing opens without a click or Return, and cards for `ssh` and `mosh` don’t offer paths, because they belong to another machine. The keyboard needs cards; the mouse also works in the classic view.

### Tabs

The bar goes at the top, left, or right: View ▸ Tabs, or `tab-position = top | left | right`. At the top it only appears when needed; on the side it’s always visible, and you can drag its edge (`tab-bar-width` is the initial width).

- **Name:** double-click the tab. Return saves, Escape cancels, and empty restores the automatic title.
- **Color and pin:** right-click the tab, or use the Window menu. The eight colors come from the theme.
- **Order:** drag; a line marks where it will land when you let go. Pinned tabs always go first; inside a group, first in the group.
- **Branch:** in a vertical bar, each tab shows below its name the Git branch its active pane is on (or the start of the hash, if there’s no branch) and, outside a repository, its folder. With the bar at the top, when you hover over it. It updates when you change folders, when a command finishes, and every three seconds.

#### Groups

There are two ways to group, and `tab-groups = manual | repository` says which one is used. You can also change it in View ▸ Tabs (on Linux, in the window menu), which saves it to the configuration.

- **By hand** (`manual`): drop a tab on the middle of another and they join in a group, with the name ready to type; if the other one already had a group, it joins that. You can also drop it on the group’s header, or right-click ▸ “Move to group”. To take it out, drop it below all the others. Double-click the header to rename it; with another group’s name, they merge. A new tab starts in the current one’s group.
- **By repository** (`repository`): each tab goes to its repository’s group on its own and changes groups when you `cd`. Worktrees go with their repository; submodules, separately. Tabs that aren’t in one stay ungrouped. Groups made by hand are kept for when you go back to that mode.

Clicking the header collapses the group: what’s left is the number of tabs and the most important [mark](#notifications) among those it hides. The selected tab is always visible. Dragging the header moves the whole group, and right-clicking lets you ungroup it or close all its tabs.

With no default shortcut, for `keybind`: `new_tab_group`, `ungroup_tab`, and `toggle_tab_group`.

Pinned tabs come back when you open antTerm, with their name, color, group, splits, the contents they had ([history](#history)), and a new shell in their folder. Closing the window or the app doesn’t forget them; unpinning them, closing the tab (it asks for confirmation), or ending its shell does. If its folder isn’t there (an unmounted drive), the shell opens in `working-directory` or your home folder, and the original is still remembered until you move to another one. If its shell fails to open, it stays saved. They’re stored in `~/.local/state/antterm/tabs`, or in `$XDG_STATE_HOME/antterm/tabs`.

### Workspaces

Choose **Save Workspace…** from **File** on macOS or the main menu on Linux. Give the file a name such as `project.antterm`. **Open Workspace…** creates new windows and keeps your existing windows open. Save separate files for different projects or save again to update a file. Changes are not saved automatically.

Each file preserves windows and tabs, custom names, colors, manual groups, pins, splits, proportions, directories and the selected tab and pane. The current window size settings and grouping mode apply. Each pane starts a fresh shell. Missing directories fall back to the usual startup directory.

Workspaces work with history disabled. Files contain paths and names in plain text. They exclude commands and output and do not resume processes. Pinned tabs in the copy also persist as pins. Each file supports up to 32 windows, 256 panes and 2 MiB.

### History

Like a browser’s: tabs you close, on purpose or by mistake, can be reopened for a month with what was on screen.

- **Reopen the last one:** ⌘⇧T (Ctrl+Shift+Z on Linux). Repeat it to keep going back. What was closed at once, such as a whole window, comes back together.
- **See everything:** ⌘Y (Ctrl+Shift+H on Linux). A list by day with a preview; the search looks at names, folders, commands, and contents. Return or a double-click reopens the selected one.
- **When you open antTerm again,** a notice offers the tabs from last time, even after a crash. Later it stays in the menu: “Reopen tabs from last time”.

The name, color, group, splits, and colored text come back; below them, a line with the date and a new shell in the same folder. Nothing is run: programs that were running don’t come back, and earlier cards show as plain text. Tabs where nothing was run aren’t saved.

**Privacy.** Contents are saved in `~/.local/state/antterm/history` (or `$XDG_STATE_HOME/antterm/history`), readable only by your user but **unencrypted**: this includes everything that appeared on screen, including any passwords or keys that were shown. Clearing the screen (⌘K, Ctrl+Shift+K on Linux) also deletes it from disk; in the history window you can delete one tab or all of them. With `tab-history = false` nothing is saved and what was saved from open tabs is deleted; pinned tabs then come back without contents.

For each pane, the last 10,000 lines are saved, up to 4 MB, ten seconds after a change (less often if it never stops writing) and on closing. Closed tabs are kept for 30 days and up to 500 MB: `tab-history-days` and `tab-history-size`.

Choosing the position in the menu changes only that line of your configuration. If the file is read-only, it applies to that session and you’re told. The `rename_tab`, `toggle_tab_pin`, `tab_color:red` (or `none`), and `tab_position:left` actions have no shortcut; you can give them one:

```ini
keybind = cmd+shift+r=rename_tab
```

### Project tasks

⌘R (Ctrl+Shift+R on Linux) shows what can be run in the pane’s folder, with a search field. Return or a double-click runs the selected one; ⌘Return (Ctrl+Enter), in another tab. The last ones you ran come first: ⌘R and Return repeats the last one. The exact command is always shown at the bottom.

| File | Tasks |
|---|---|
| `package.json` | Its `scripts`, with npm, pnpm, yarn, or bun depending on `packageManager` or the lock file |
| `Makefile` | Targets, with the comment above or `## text` as the description |
| `justfile` | Public recipes |
| `Taskfile.yml` | Tasks that aren’t internal |
| `Cargo.toml`, `go.mod`, `Package.swift` | Build, test, and run |
| `composer.json` | Its `scripts` |

- **Folders:** the pane’s, those above it up to the root of the repository, and those directly inside the root. The shell doesn’t move: each tool’s own option is used, such as `npm --prefix`.
- **Where it runs:** in the pane if its prompt is empty. If a program is running or something is typed, in a new tab; also if [cards](#command-cards) are off, because without them there’s no way to know. (Without cards, with fish or an old shell such as macOS’s bash, the tab opens but the task isn’t typed.)
- **With parameters:** a just recipe that needs them has “…” and is typed without running, so you can complete it.

Opening the list only reads files; it doesn’t run anything from the project. That’s why tasks that one file includes from another don’t appear.

### Notifications

When a command that took 10 seconds or more finishes in a tab you aren’t looking at, antTerm sends a system notification (“✓ npm test”, “Finished · 2 min 14 s · web · ~/web”) and leaves a mark on the tab: ✓ if it went well, ✗ if it failed, ● if a program asked for it. Clicking the notification opens that tab and pane. When you look at the tab, the mark and the notification go away.

You’re considered to be looking at it if it’s the selected tab in the active window, even if the command runs in another pane of the same tab. You aren’t notified if you stop it with Ctrl+C. With a single tab, at the top and with no pin, name, or color, there’s no bar and so no mark: only the notification.

| Option | Default | |
|---|---|---|
| `command-notifications` | `true` | Notify when a command finishes |
| `command-notifications-after` | `10` | After how many seconds, from 1 to 86400 |
| `program-notifications` | `true` | Those that programs ask for |

- **When a command finishes:** the shell says so, so it needs the same as [cards](#command-cards): zsh, bash, or fish with `command-cards = true`. Inside SSH or tmux the whole session counts. If a full-screen program dies without restoring the screen (vim when the SSH connection drops), the end isn’t detected.
- **Asked for by programs:** with `OSC 9 ; text` or `OSC 777 ; notify ; title ; text`, also over SSH. For example, `printf '\e]9;Done\a'`. One every 5 seconds per pane; if more arrive, the last one is shown.
- **Permission:** macOS asks for it with the first notification. If you deny it, you still get the mark; change it in Settings ▸ Notifications. On Linux, GNOME requires the `.desktop` file to be installed (`linux/install.sh` does it).
- **Privacy:** the notification shows the command and the folder, also on the lock screen if the system allows it.

### Git panel

When you `cd` into a repository, a panel appears on the right (if the window is at least 700 points wide). ⌘⌥G shows or hides it; you can drag the divider. It updates by itself when files change, also if you use `git` in the terminal.

- **Base branch:** which branch it comes from, at which commit it forked, and how many commits each side has. Git doesn’t record this: it’s taken from `gh-merge-base`, the reflog or, if there’s nothing better, the main branch (“assumed base”). You can choose another base; the choice lasts while you stay in that repository.
- **Graph:** the current branch and its base, all branches, or a comparison with another one. Click selects, ⌘-click selects several, and double-click shows the changes. You can cherry-pick (several, in chronological order), revert, and create branches; the context menu adds more.
- **Changes:** stage and unstage files, view diffs, discard, commit (⌘↩), amend, and commit and push. If there’s a conflict, it offers to continue, skip, or abort.
- **PR:** state, review, and checks of the branch’s PR, and a form to create it with [`gh`](https://cli.github.com) and the session you already have. Without `gh`, or on GitLab and Bitbucket, it opens the web page for creating it.
- **Remote:** fetch, pull (fast-forward only; rebase and merge in the ••• menu), push, and stash.

Fetch, pull, push, and PR creation only happen if you ask for them. The only automatic network request is reading the branch’s PR on GitHub with `gh` (turn it off with `git-pull-requests = false`). Push always publishes to a remote branch with the same name, never to another one set as upstream. Discard, revert, rebase, abort, undo commit, force push (with `--force-with-lease`), and create PR ask for confirmation. Discarded new files go to the Trash.

### Command palette

Press **⌘⇧P** on macOS or **Ctrl+Shift+P** on Linux. You can also choose **Command Palette…** from View (macOS) or the main menu (Linux).

Type part of an action name or its configuration identifier. For example, `tab` finds “Previous tab” and `new_split` shows both split directions. Search accepts abbreviations and ignores case and accents. Each action shows its shortcut when assigned.

Use ↑ and ↓ to select, Enter to run or Esc to cancel. You can also click a row. Search text stays in the palette. To add another shortcut, put `keybind = f5=command_palette` in the configuration.

### Shortcuts

| Action | Shortcut |
|---|---|
| Command palette | ⌘⇧P |
| New window / tab | ⌘N / ⌘T |
| Split right / down | ⌘D / ⌘⇧D |
| Close pane / tab / window | ⌘W / ⌘⌥W / ⌘⇧W |
| Reopen closed tab / history | ⌘⇧T / ⌘Y |
| Project tasks | ⌘R |
| Switch tabs | ⌃Tab, ⌃⇧Tab, ⌘1…⌘8, ⌘9 (last) |
| Move between panes | ⌘⌥ arrows |
| Resize / equalize / zoom pane | ⌘⌃ arrows / ⌘⌃0 / ⌘⇧↩ |
| Copy / paste / select all | ⌘C / ⌘V / ⌘A |
| Show or hide the Git panel | ⌘⌥G |
| Find; older / newer | ⌘F; ⌘G / ⌘⇧G |
| Previous / next card | ⌘↑ / ⌘↓ |
| Next / previous error | ⌘E / ⌘⇧E |
| Open a link or a file | ⌘-click |
| Text size | ⌘+ / ⌘− / ⌘0 |
| Clear screen and scrollback | ⌘K |
| Open / reload configuration | ⌘, / ⌘⇧, |

⇧ while dragging selects text even if the program uses the mouse. ⌘-click opens links.

### Configuration

The app reads `~/.config/antterm/config` (or `$XDG_CONFIG_HOME/antterm/config`). The file is created the first time you choose “Open configuration…” or change the tab bar from the menu. The format is `key = value`, with Ghostty’s names where the meaning matches. It’s created in the app’s language; one you already have isn’t touched. All the options are in [Resources/config.example](Resources/config.example).

```ini
font-family = Menlo
font-size = 14
theme = light:ant-light,dark:ant-dark
cursor-style = bar
macos-option-as-alt = left
keybind = cmd+ctrl+e=equalize_splits
```

`font-family` takes a family or a family with its weight (`Fira Code Light`). If it isn’t installed, the system font is used and antTerm tells you at startup.

**Language.** antTerm appears in English or Spanish, depending on the system language; if it’s neither, in English. To choose, set `language = en` or `language = es`; it takes effect after a restart. It doesn’t change the language of the programs you run, and Git’s replies may appear in another one.

**Prompt icons.** The arrows and branch in themes such as agnoster are drawn by antTerm, with any font. The other icons in Powerlevel10k, Starship, and the like come from any installed [Nerd Font](https://www.nerdfonts.com), even if the terminal’s font is a different one; if there’s none, you see a box.

To use another file: `open -n build/antTerm.app --args --config /path/config`.

## Architecture

```
keyboard/mouse → TerminalView → Session → PTY → shell
                                    ↑ reader thread
screen ← Metal ← Renderer ← Terminal (VT state, protected by a lock)

Session and Terminal are Swift wrappers; the PTY, threads, and state live in Rust.
```

| Path | Contents |
|---|---|
| `rust/core` | Engine: parser, screen, scrollback, selection, input encoding, session, configuration, and Git; no interface |
| `rust/ffi`, `Sources/CAnt` | The engine as a static library with C functions, and its header |
| `Sources/AntBridge` | Data passing between Swift and Rust |
| `Sources/TerminalCore` | The terminal, sessions, and configuration as Swift types, and the split tree; no AppKit |
| `Sources/GitKit` | Repository, PR, and graph as Swift types; no interface |
| `Sources/antTerm` | Windows, view, menus, Git panel (SwiftUI), glyph atlas (CoreText), rendering (Metal), and smoke test |
| `Sources/antTerm/TerminalView`, `rust/linux/src/view` | Per-pane input, pointer, clipboard and search on macOS and Linux |
| `Tools` | Build, tests, and Unicode tables |
| `Resources` | Icon (`antTerm.png` is the original), `Info.plist`, and example configuration in both languages |

Both interfaces use the [engine search](rust/core/src/search.rs). Each pane caches matches for its active query. With unchanged history, moving between matches only changes the index. Extending a query with few matches rescans candidate logical lines, including soft wraps. New output, card visibility changes and resizing refresh results. The view batches changes over 150 ms and preserves the reading position. Closing search releases the cache.

Each pane has a thread that reads the PTY and updates the state; the main thread draws at most once per screen refresh. With no changes it doesn’t draw, except for the cursor blinking.

The Git panel runs the installed `git` on a separate queue, without going through a shell. Automatic reads take no locks and don’t run `fsmonitor`, external diffs, or signature verifiers set by the repository. The first action reads the `PATH` from your login shell so that hooks can find their tools.

Code comments and internal documents are in Spanish.

## Tests

GitHub Actions runs [CI](.github/workflows/ci.yml) on every pull request and push to `master`. It tests macOS ARM64 and Linux x86_64, checks license notices and runs Clippy on the engine. Rust formatting differences are attached for reference and do not block CI. You can also start it from Actions → CI → Run workflow.

```bash
Tools/test.sh
```

First it runs the 342 Rust engine tests that apply to macOS, cards included, and then 100 in Swift, which exercise all of it through the wrappers: VT sequences, Unicode, scrollback, input, configuration, splits, random input, and Git (temporary repositories with on-disk remotes). Sixteen of the Swift ones run processes in real PTYs, including zsh, vim, Neovim, less, top, and curses. The Neovim one is skipped if it isn’t in `/opt/homebrew/bin`; the curses one needs `python3`.

```bash
build/antTerm.app/Contents/MacOS/antTerm --smoke-test /tmp/ant-humo
```

The smoke test opens the real app for a few seconds and makes 589 checks with keyboard and mouse events: commands, cards, Ctrl+C, copy/paste, search, vim, resizing, splits, tabs, history, notifications (without sending them), project tasks, and the Git panel. The PR part uses a simulated `gh`; no real PR has been created. It saves screenshots of the rendering and uses a private clipboard. The events are synthetic: it’s no substitute for using it by hand, especially with an IME, several monitors, or full screen.

With `ANTTERM_LANGUAGE=en` it takes another, shorter path: it opens menus, tabs, history, tasks, and the Git panel, and fails if it finds Spanish text or an untranslated key. SwiftUI text can’t be read from inside, so you have to look at its screenshots.

```bash
ANTTERM_LANGUAGE=en build/antTerm.app/Contents/MacOS/antTerm --smoke-test /tmp/ant-humo-en
```

### Engine benchmarks

From the repository root, use Python 3 and Cargo to save a baseline before a change and compare it afterwards. Choose a fresh filename for each baseline. With no options the script writes a timestamped JSON file under `build/bench/`.

```bash
python3 Tools/bench.py --output build/bench/before.json
python3 Tools/bench.py --compare build/bench/before.json
```

The optimized suite measures ASCII and ANSI/Unicode input, searches across 10,000 and 100,000 lines, reflow from 100 to 60 columns and layout with 10 cards (1,000 operations per sample). It excludes fixture setup, PTY and screen rendering. After one warm-up it collects nine samples and reports the median and median absolute deviation (MAD) per operation. Positive changes mean more time. Repeat on the same idle machine with the same power settings. Reports record the revision and whether local changes were present. Comparisons require matching suite, platform, CPU and compiler.

To measure navigation across 100,000 cached matches, run this test. It reports median engine time per step, excluding drawing and communication with the interface.

```bash
cargo test --locked --release --manifest-path rust/Cargo.toml -p antterm-core cached_navigation -- --ignored --nocapture
```

Last reference measurement (M3 Pro): `seq 1 400000` in 0.5 s. Preparing a 100×60 frame with 10 cards costs 0.026 ms of CPU with short lines, like those from `seq`, and 0.045 to 0.050 ms with long lines, like those from `ls -l`. It hasn’t been compared with Ghostty.

## Limitations compared with Ghostty

Ghostty is much more mature, complete, and tested. antTerm doesn’t have:

- ligatures or shaping for complex (Arabic, Indic) or bidirectional text;
- images (Kitty, Sixel, iTerm2);
- `sudo` and `ssh` integration, or moving the prompt cursor with a click. When the width changes, a long prompt can leave remnants;
- collapsing cards or saving them on close;
- its own terminfo (it uses `TERM=xterm-256color`), a drop-down quick terminal, an inspector, AppleScript, secure keyboard entry, or reviving programs from a previous session;
- a theme catalog (there are only three), background blur, automatic installation of updates, or notarization;
- a Windows version.

Also:

- The Kitty protocol doesn’t report presses of modifiers alone or tell the numeric keypad apart. Rectangular modes and DEC character protection aren’t implemented, and neither `vttest` nor `esctest` has been run. All of this also applies to Linux.
- The width of some composite emoji may differ from what the shell calculates and throw off editing of that line.
- OSC 52 can copy, but not read the clipboard.
- Shortcuts with `[` and `]` can’t be typed on some keyboards, such as the Spanish one; use ⌃Tab and ⌘⌥ arrows, or remap them.
- The Git panel doesn’t stage individual hunks of a file, edit conflicts, or do interactive rebases, and it doesn’t manage submodules. SSH keys with a passphrase must be in the agent. A `clean` filter defined in `.git/config` can run when the status is read, as with `git status`.
- Tabs can’t be moved to another window. With two copies of the app open at once, for pinned tabs whatever either of them saves last wins.
- The panel follows the shell’s directory, not that of programs or SSH sessions you run inside it.
- The split tree is the only part of the engine still written twice (Swift and Rust): on each system it arranges views of its own interface.
- Search and reflow go through the whole scrollback: with very high limits you’ll notice.

## antTerm on Linux

A GTK 4 app on the same engine: the same features, with [tabs](#tabs), [notifications](#notifications), and [history](#history) (in the window menu and with a right-click), [command cards](#command-cards), the same Git panel, and the same configuration format.

### Build and install

Requirements: Rust with Cargo (tested with 1.98), GTK 4.12 or later with its development files, `pkg-config`, a C compiler, and `git`. The first build downloads from crates.io the versions pinned in [rust/Cargo.lock](rust/Cargo.lock) (`gtk4`, `libc`, and what they need).

```bash
linux/install.sh
```

It installs the program, icon, and menu entry in `~/.local`. The download package includes `instalar.sh`, which does the same without building; `./instalar.sh --uninstall` removes it. On Debian the packages are `libgtk-4-dev pkg-config git`. On NixOS, use the package below.

```bash
antterm --working-directory ~/project
```

`antterm -e program` opens that program instead of the shell.

### Nix package and antOS

`rust/` is a flake with the `antterm` package and an overlay. `flake.lock` pins the same nixpkgs as antOS. To build it on Linux:

```bash
nix build path:./rust
```

To make it the antOS terminal, add antTerm as an input in its `flake.nix` and select it in the option that already exists:

```nix
inputs.antterm = { url = "path:/path/to/antterm/rust"; inputs.nixpkgs.follows = "nixpkgs"; };

# in the machine’s modules:
nixpkgs.overlays = [ antterm.overlays.default ];
services.antos.desktop.terminal = pkgs.antterm;
```

The name `antterm` must also appear in the arguments of `outputs`. With a local path it only builds on that computer; for the antOS ISO or CI, antTerm will have to be in a reachable Git repository.

### Shortcuts

| Action | Shortcut |
|---|---|
| Command palette | Ctrl+Shift+P |
| New window / tab | Ctrl+Shift+N / Ctrl+Shift+T |
| Split right / down | Ctrl+Shift+O / Ctrl+Shift+E |
| Close pane / quit | Ctrl+Shift+W / Ctrl+Shift+Q |
| Reopen closed tab / history | Ctrl+Shift+Z / Ctrl+Shift+H |
| Project tasks | Ctrl+Shift+R |
| Switch tabs | Ctrl+Tab, Ctrl+Shift+Tab, Alt+1…Alt+8, Alt+9 (last) |
| Move between panes | Ctrl+Alt+arrows |
| Resize / equalize / zoom pane | Ctrl+Alt+Shift+arrows / Ctrl+Alt+0 / Ctrl+Shift+Enter |
| Copy / paste / select all | Ctrl+Shift+C / Ctrl+Shift+V / Ctrl+Shift+A |
| Show or hide the Git panel | Ctrl+Shift+G |
| Find | Ctrl+Shift+F |
| Previous / next card | Ctrl+Shift+↑ / Ctrl+Shift+↓ |
| Next / previous error | Ctrl+Shift+J / Ctrl+Alt+J |
| Open a link or a file | Ctrl+click |
| Text size | Ctrl++ / Ctrl+− / Ctrl+0 |
| Clear screen and scrollback | Ctrl+Shift+K |
| Full screen | F11 |
| Open / reload configuration | Ctrl+, / Ctrl+Shift+, |

The middle button pastes the selection. Shift while dragging selects text even if the program uses the mouse, and Ctrl+click opens links. In the panel, Ctrl+Enter creates the commit.

The configuration is in `~/.config/antterm/config`; the options, in [rust/linux/data/config.example](rust/linux/data/config.example). Text that GTK adds on its own always follows the system language.

### Architecture

| Path | Contents |
|---|---|
| `rust/core` | The shared engine, and the splits for the Linux version |
| `rust/linux` | Windows, view, Git panel, and internal test, in GTK 4 |
| `linux`, `Tools/linux.sh` | Installation and test environment in a container |

Each row is stored already drawn and only redone if it changes; GTK composites it with the GPU when available.

### Tests

```bash
Tools/test-linux.sh
```

It needs Podman. The first time, it creates an image from `rust:slim` with Debian packages ([linux/Containerfile](linux/Containerfile)). It runs five groups and saves screenshots in `build/pruebas-linux`:

- **Engine:** 344 tests with bash, and then the shell integration ones again with zsh (39) and fish (43). The Neovim one is skipped if it isn’t installed, as in that container.
- **App from the inside:** 693 checks, at scale 1 and 1.25, of the terminal and scrolling (with and without cards), command cards, tabs, history, notifications (without sending them), project tasks, splits, and the Git panel, with temporary repositories and a simulated `gh`.
- **Keyboard and mouse:** 148 checks with a virtual keyboard, mouse, trackpad, and input method on a headless Wayland desktop (sway).
- **In English:** 169 checks that windows, menus, and questions are translated and fit.
- **Installers:** 51 checks of installing, removing, and choosing the language, with the system in several languages.

To build the Nix package in a container and run the app-from-the-inside, keyboard and mouse, and English tests against the result (screenshots in `build/pruebas-nix`):

```bash
Tools/test-nix.sh
```

It uses the nixpkgs included in the `nixos/nix` image (GTK 4.24), not the one pinned in `flake.lock`.

### Engine speed

An M3 Pro, the same input, and the same measuring program against the current engine and the previous one in Swift, now retired:

| Test | Rust | Swift (retired) |
|---|---|---|
| Parse plain text | 315 MB/s | 193 MB/s |
| Parse color and UTF-8 | 167 MB/s | 51 MB/s |
| `cat` of 12 MB with color, through the PTY | 136 ms | 355 ms |
| `seq 1 400000`, through the PTY | 380 ms | 370 ms |
| Search 10,000 lines | 2.2 ms | 11.7 ms |
| Read a 200×60 screen to draw it | 6.9 µs | 1.9 µs |

### Linux-specific limits

- It has only been tested on ARM64, inside Debian 13 and Nix containers, with sway and software rendering. Still to be tested: x86_64 (the Nix package evaluates, but hasn’t been built), a real GPU, X11, GNOME, KDE, and a booted NixOS or antOS.
- Input methods such as IBus or Fcitx haven’t been tested, nor emoji and Chinese or Japanese characters on screen: the container doesn’t have those fonts.
- Changes made by other programs in subfolders can take about 3 seconds to appear in the panel, and are only checked while the window is active.

## Publishing a version

1. Change the number in `rust/Cargo.toml`, `rust/ffi/Cargo.toml`, and `Resources/Info.plist`, build so the `Cargo.lock` files are updated, and push everything.
2. Push the tag, with the same number:

```bash
git tag v0.4.0 && git push origin v0.4.0
```

GitHub runs the tests, builds for Mac and Linux on Intel and ARM, and publishes a preview version with [these notes](.github/notas-release.md). If something fails, nothing is published. To rehearse without publishing, run the “Versión” workflow by hand from Actions.

`Tools/paquete.sh` puts the package for the computer it runs on in `dist/`. The page is in `web/` (in English, in `web/en/`) and is published automatically when it changes on `master`.

## Licenses

antTerm’s code is published under the [Apache 2.0 license](LICENSE): you can use, modify, and distribute it, also in commercial products, keeping the notices in [NOTICE](NOTICE). Unless you say otherwise, what you contribute to the project is under that same license.

**The name and icon aren’t included.** You can distribute unmodified copies with them, but a modified version must use another name and another icon. © 2026 Juan Sebastian Vernaza Lopez, all rights reserved for `Resources/antTerm.png`, `Resources/antTerm.icns`, and `rust/linux/data/icons`.

**Third party.** The macOS app uses system frameworks and the installed fonts, and links the Rust standard library and the `libc` crate. The Linux app uses GTK (LGPL) as a system library and also links other crates, among them `gtk4`. The width tables derive from the Unicode Character Database (© Unicode, Inc.). The texts are in [Resources/AVISOS-TERCEROS.txt](Resources/AVISOS-TERCEROS.txt), and those for the standard library, in the `COPYRIGHT-library.html` that `Tools/build.sh` copies from your version of Rust. Anyone distributing binaries must include both along with `LICENSE` and `NOTICE`.

If the dependencies change, regenerate the notices (with `--check` they’re only checked):

```bash
Tools/linux.sh python3 /src/Tools/licencias.py > Resources/AVISOS-TERCEROS.txt
```

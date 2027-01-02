// ABI C del motor en Rust (rust/ffi/src/lib.rs): ambas partes deben cambiar a la vez.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#pragma clang assume_nonnull begin

// Bytes creados en Rust; ptr nulo significa «sin valor». Se liberan con ant_buf_free.
typedef struct { uint8_t *_Nullable ptr; size_t len, cap; } AntBuf;
void ant_buf_free(AntBuf b);

typedef struct AntTerminal AntTerminal;
typedef struct AntSession AntSession;
typedef struct AntLock AntLock;
typedef struct AntStore AntStore;
typedef struct AntPace AntPace;

typedef struct { uint32_t cp, fg, bg, ul; uint16_t flags, link; } AntCell;
typedef struct { int64_t anchor_line, anchor_col, head_line, head_col; bool rectangular; } AntSelection;
typedef struct {
    int64_t cols, rows, cursor_x, cursor_y, scrollback, first_abs, view_offset, cell_w, cell_h, sync_ms;
    uint32_t kitty_flags, modes;
    uint16_t mouse;
    uint8_t mouse_format, cursor_shape, default_shape;
    bool cursor_blink, default_blink, is_alt, has_selection;
    AntSelection selection;
} AntState;
typedef struct { uint32_t foreground, background, cursor; bool has_cursor; uint32_t palette[256]; } AntColors;
typedef struct { uint8_t kind, mods, action; uint32_t value, shifted; } AntKey;
// kind: 0 celda, 1 cabecera (card y col), 2 separación (la celda más cercana).
typedef struct { uint8_t kind; uint32_t card; int64_t line, col; } AntHit;
typedef void (*AntOnEvent)(void *ctx, uint8_t kind, const uint8_t *text, size_t len);

// Terminal
AntTerminal *ant_term_new(size_t cols, size_t rows, size_t scrollback);
void ant_term_free(AntTerminal *t);
void ant_term_feed(AntTerminal *t, const uint8_t *_Nullable p, size_t n);
AntState ant_term_state(const AntTerminal *t);
void ant_term_colors(const AntTerminal *t, bool base, AntColors *out);
void ant_term_set_colors(AntTerminal *t, const AntColors *c);
void ant_term_set_cursor(AntTerminal *t, uint8_t shape, bool blink);
void ant_term_set_cell(AntTerminal *t, size_t w, size_t h);
void ant_term_set_selection(AntTerminal *t, const AntSelection *_Nullable s);
const AntCell *_Nullable ant_term_line(const AntTerminal *t, int64_t abs, size_t *count, bool *wrapped);
AntBuf ant_cell_text(uint32_t cp);
void ant_term_scroll(AntTerminal *t, ptrdiff_t delta);
void ant_term_scroll_bottom(AntTerminal *t);
void ant_term_reveal(AntTerminal *t, int64_t abs);
void ant_term_resize(AntTerminal *t, size_t cols, size_t rows);
void ant_term_clear(AntTerminal *t);
void ant_term_reset(AntTerminal *t);
void ant_term_report_color_scheme(AntTerminal *t);
AntBuf ant_term_title(const AntTerminal *t);
AntBuf ant_term_screen_text(const AntTerminal *t);
AntBuf ant_term_row_text(const AntTerminal *t, size_t y);
AntBuf ant_term_link(const AntTerminal *t, uint16_t id);
AntBuf ant_term_url(const AntTerminal *t, int64_t line, int64_t col);
AntBuf ant_term_text_in(const AntTerminal *t, const AntSelection *s);
AntBuf ant_term_selected_text(const AntTerminal *t);
AntSelection ant_term_word(const AntTerminal *t, int64_t line, int64_t col);
AntSelection ant_term_logical_line(const AntTerminal *t, int64_t line, int64_t col);
bool ant_term_selected_columns(const AntTerminal *t, const AntSelection *s, int64_t line, size_t *from, size_t *to); // ambas incluidas
void ant_term_select_all(AntTerminal *t);
AntBuf ant_term_search(const AntTerminal *t, const uint8_t *_Nullable p, size_t n);
AntBuf ant_term_find_match(AntTerminal *t, const uint8_t *_Nullable p, size_t n, int32_t direction);
AntBuf ant_term_responses(AntTerminal *t);
void ant_term_events(AntTerminal *t, void *ctx, AntOnEvent f);
AntBuf ant_term_encode(const AntTerminal *t, const AntKey *k, const uint8_t *_Nullable text, size_t n);
AntBuf ant_term_encode_mouse(const AntTerminal *t, uint8_t kind, uint32_t button, uint8_t mods, int64_t x, int64_t y, int64_t px, int64_t py);
AntBuf ant_term_encode_paste(const AntTerminal *t, const uint8_t *_Nullable p, size_t n);

// Disposición y tarjetas. Las alturas son píxeles físicos desde el borde superior de la rejilla.
void ant_term_set_metrics(AntTerminal *t, int32_t cell, int32_t header, int32_t gap);
AntBuf ant_term_layout(const AntTerminal *t);
AntHit ant_term_hit(const AntTerminal *t, size_t col, int32_t y);
void ant_term_screen_cell(const AntTerminal *t, size_t col, int32_t y, size_t *x, size_t *row);
void ant_term_cursor_at_end(const AntTerminal *t, int32_t *x, int32_t *y);
void ant_term_scroll_px(AntTerminal *t, int64_t delta);
bool ant_term_at_bottom(const AntTerminal *t);
bool ant_term_should_follow(const AntTerminal *t);
void ant_term_keep_view(AntTerminal *t);
void ant_term_enable_cards(AntTerminal *t, const uint8_t *_Nullable key, size_t n);
void ant_term_set_cards_visible(AntTerminal *t, bool on);
AntBuf ant_term_card_header(const AntTerminal *t, uint32_t id, bool buttons);
AntBuf ant_term_card_text(const AntTerminal *t, uint32_t id, uint8_t action);
bool ant_term_can_repeat(const AntTerminal *t, uint32_t id);
bool ant_term_prompt_is_empty(const AntTerminal *t);
bool ant_term_cards_active(const AntTerminal *t);
int64_t ant_term_step_card(const AntTerminal *t, int64_t from, ptrdiff_t delta); // -1: ninguna
void ant_term_reveal_card(AntTerminal *t, uint32_t id);
double ant_term_next_tick(const AntTerminal *t); // segundos; -1: nada en marcha
AntBuf ant_term_accessible_text(const AntTerminal *t);
uint64_t ant_term_changes(const AntTerminal *t);
AntBuf ant_term_snapshot(const AntTerminal *t);
AntBuf ant_term_last_command(const AntTerminal *t);

// Sesión. Los avisos llegan desde el hilo lector; release es la última llamada.
typedef struct {
    void *ctx;
    void (*output)(void *ctx);
    AntOnEvent event;
    void (*exit)(void *ctx, int32_t code);
    void (*release)(void *ctx);
} AntHandler;
const AntSession *_Nullable ant_session_open(const uint8_t *_Nullable p, size_t n, int32_t *error);
bool ant_session_run(const AntSession *s, AntHandler h);
void ant_session_free(const AntSession *s);
bool ant_session_used(const AntSession *s);
int32_t ant_session_pid(const AntSession *s);
AntLock *ant_session_lock(const AntSession *s, AntTerminal *_Nullable *_Nonnull terminal);
void ant_session_unlock(AntLock *l);
void ant_session_write(const AntSession *s, const uint8_t *_Nullable p, size_t n);
void ant_session_resize(const AntSession *s, size_t cols, size_t rows, size_t cell_w, size_t cell_h);
bool ant_session_busy(const AntSession *s);
AntBuf ant_session_directory(const AntSession *s);
AntBuf ant_session_foreground(const AntSession *s);
void ant_session_terminate(const AntSession *s);

// Idioma: las lenguas del sistema, por orden; devuelve la elegida. Textos: clave y parejas de nombre y valor.
AntBuf ant_language_start(const uint8_t *_Nullable p, size_t n);
AntBuf ant_check_updates(bool automatic);
AntBuf ant_palette(const uint8_t *_Nullable p, size_t n, bool pinned);
AntBuf ant_text(const uint8_t *_Nullable p, size_t n);

// Configuración
AntBuf ant_config_load(void);
AntBuf ant_config_parse(const uint8_t *_Nullable p, size_t n);
AntBuf ant_config_path(void);
AntBuf ant_config_unescape(const uint8_t *_Nullable p, size_t n);
// Clave, valor, plantilla y ruta. Devuelve el error; sin valor si fue bien.
AntBuf ant_config_save(const uint8_t *_Nullable p, size_t n);
AntBuf ant_key_trigger(const uint8_t *_Nullable p, size_t n);
double ant_luminance(uint32_t color);
AntBuf ant_version(void);

// Pestañas (rust/core/src/tabs.rs)
AntBuf ant_tab_name(const uint8_t *_Nullable p, size_t n);
bool ant_tab_moved(const uint8_t *_Nullable p, size_t n, const uint8_t *_Nullable configured, size_t m);
AntBuf ant_tab_colors(void);
AntBuf ant_tabs_load(void);
// Devuelve el error; sin valor si fue bien.
AntBuf ant_tabs_save(const uint8_t *_Nullable p, size_t n);

// Histórico (rust/ffi/src/history.rs). El almacén puede usarse desde cualquier hilo; los AntBuf sueltos son el error, sin valor si fue bien.
AntBuf ant_workspace_save(const uint8_t *_Nullable p, size_t n);
AntBuf ant_workspace_load(const uint8_t *_Nullable p, size_t n);
bool ant_history_exists(void);
const AntStore *_Nullable ant_history_open(const uint8_t *_Nullable dir, size_t n, AntBuf *error); // sin carpeta, la de siempre
void ant_history_free(const AntStore *s);
AntBuf ant_history_new_id(const AntStore *s);
AntBuf ant_history_save(const AntStore *s, const uint8_t *_Nullable p, size_t n);
AntBuf ant_history_list(const AntStore *s, uint8_t which); // 0 cerradas, 1 último cierre, 2 última vez
AntBuf ant_history_get(const AntStore *s, const uint8_t *_Nullable id, size_t n);
AntBuf ant_history_reopenable(const AntStore *s, const uint8_t *_Nullable id, size_t n);
void ant_history_touch(const AntStore *s);
AntBuf ant_history_text(const AntStore *s, const uint8_t *_Nullable id, size_t n, size_t pane); // sin valor si no hay
AntBuf ant_history_find(const AntStore *s, const uint8_t *_Nullable id, size_t n, const uint8_t *_Nullable query, size_t m); // la línea
AntBuf ant_history_delete(const AntStore *s, const uint8_t *_Nullable id, size_t n);
AntBuf ant_history_clear(const AntStore *s);
void ant_history_prune(const AntStore *s, size_t days, size_t megabytes);
double ant_history_wait(size_t bytes); // segundos
AntBuf ant_history_runs(const uint8_t *_Nullable p, size_t n, const AntColors *c, size_t last_lines);
AntBuf ant_history_label(uint8_t kind, int64_t t); // 0 día, 1 hora, 2 nota

// Rutas de archivo y editor (rust/ffi/src/places.rs)
AntBuf ant_term_place(const AntTerminal *t, int64_t line, int64_t col);
AntBuf ant_term_card_places(const AntTerminal *t, uint32_t card);
int64_t ant_term_error_card(const AntTerminal *t, int64_t selected); // -1, ninguna
AntBuf ant_file_resolve(const uint8_t *_Nullable p, size_t n);
AntBuf ant_file_errors(const uint8_t *_Nullable p, size_t n);
AntBuf ant_editor_open(const uint8_t *_Nullable p, size_t n);

// Grupos, repositorio y peso de la fuente (rust/ffi/src/groups.rs)
AntBuf ant_groups_arrange(const uint8_t *_Nullable p, size_t n);
AntBuf ant_groups_drop(const uint8_t *_Nullable p, size_t n);
AntBuf ant_groups_move(const uint8_t *_Nullable p, size_t n);
AntBuf ant_groups_target(const uint8_t *_Nullable p, size_t n);
AntBuf ant_groups_group_target(const uint8_t *_Nullable p, size_t n);
AntBuf ant_groups_labels(const uint8_t *_Nullable p, size_t n);
uint8_t ant_groups_worst(const uint8_t *_Nullable p, size_t n); // 255, ninguna
typedef struct { uint32_t fill, text, detail; } AntTabLook;
AntTabLook ant_tab_look(uint32_t background, int64_t color, bool selected); // color negativo: sin color
AntBuf ant_place(const uint8_t *_Nullable dir, size_t n);
AntBuf ant_font_weight(const uint8_t *_Nullable p, size_t n);

// Tareas del proyecto (rust/ffi/src/tasks.rs)
AntBuf ant_tasks_find(const uint8_t *_Nullable dir, size_t n);
AntBuf ant_tasks_matching(const uint8_t *_Nullable p, size_t n);
bool ant_session_run_here(const AntSession *s, const uint8_t *_Nullable command, size_t n, bool run);
void ant_session_run_when_ready(const AntSession *s, const uint8_t *_Nullable command, size_t n, bool run, const uint8_t *_Nullable directory, size_t m);

// Avisos (rust/ffi/src/notify.rs)
AntBuf ant_notice_finished(const uint8_t *_Nullable p, size_t n);
AntBuf ant_notice_asked(const uint8_t *_Nullable p, size_t n);
AntPace *ant_pace_new(void);
void ant_pace_free(AntPace *p);
double ant_pace_hold(AntPace *p); // segundos que faltan

// Git: nombre de la operación y argumentos (rust/ffi/src/git.rs).
AntBuf ant_git(const uint8_t *_Nullable p, size_t n);

#pragma clang assume_nonnull end

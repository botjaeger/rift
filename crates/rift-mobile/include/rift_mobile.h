// The C ABI of crates/rift-mobile (src/ffi.rs): the phone's terminal core.
// Every call takes the handle a constructor returned; a null handle does
// nothing. Call from the main thread only.
#ifndef RIFT_MOBILE_H
#define RIFT_MOBILE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct RiftView RiftView;

typedef struct {
  uint64_t frames;
  uint64_t slow;
  float last_ms;
  float max_ms;
} RiftFrameStats;

// A view drawing into `layer` (a CAMetalLayer*), sizes in points. NULL when
// the GPU cannot be set up. The layer must outlive the view.
RiftView *rift_view_new_metal(void *layer, float width, float height, float scale, float font_size);
void rift_view_free(RiftView *view);
void rift_view_resize(RiftView *view, float width, float height, float scale);
void rift_view_feed(RiftView *view, const uint8_t *data, size_t len);
void rift_view_resize_pane(RiftView *view, uint32_t cols, uint32_t rows);
void rift_view_feed_demo(RiftView *view, uint32_t rows);
/* Spike only: show (or leave) a full-screen program's screen. */
void rift_view_feed_demo_full_screen(RiftView *view, bool on);
void rift_view_set_scroll(RiftView *view, float y);
void rift_view_set_fps(RiftView *view, float fps);
/* Benches only: every frame sleeps `ms` (the counters' negative control). */
void rift_view_set_stall(RiftView *view, uint32_t ms);
float rift_view_content_height(RiftView *view);
uint64_t rift_view_generation(RiftView *view);
/* The view's text digest (16 hex), as the desktop dump's term_digest. Free
   with rift_string_free. */
char *rift_view_digest(RiftView *view);
void rift_view_render(RiftView *view);
// Turn a running block's ring (0..1); true while one shows: draw again then.
bool rift_view_spin(RiftView *view, float turn);
RiftFrameStats rift_view_stats(RiftView *view);

/* Strings the core returns (NULL for none); free each with rift_string_free. */
void rift_string_free(char *s);

/* Zoom and width: the fitted size (7–14 pt for the pane's columns) times
   zoom (0.6–2.0); a pane wider than the view scrolls sideways. */
void rift_view_set_scroll_x(RiftView *view, float x);
float rift_view_content_width(RiftView *view);
float rift_view_fitted_font_size(RiftView *view, float zoom);
/* The size to draw at: 11 points times zoom for shell output, which wraps to
   the view. For a full-screen program: the fitted size, or, while within the
   fit_cols columns the computer was asked for (0: none), fit_font times
   zoom (the size they were counted at; fitting and zooming again would
   count the zoom twice). */
float rift_view_font_size_for(RiftView *view, float zoom, float fit_font, uint32_t fit_cols);
void rift_view_set_font_size(RiftView *view, float size);
/* A pinch under way: draw the laid-out cells k times larger, without laying
   them out again; 1 ends it (then set the new size once). */
void rift_view_set_preview(RiftView *view, float k);
float rift_view_font_size(RiftView *view);

/* The desktop theme: "fg bg accent text_dim selection ansi0 … ansi15
   [cursor [text_muted success error]]" as hex (without cursor the cursor is
   the accent, without the last three Dark Default's). Returns whether the
   tokens parsed. */
bool rift_view_set_palette(RiftView *view, const char *tokens);

/* Selection. Points are in view coordinates. Handles: 0 start, 1 end, -1
   none. select_word_at, end_drag and select_all return the text to copy. */
int32_t rift_view_handle_at(RiftView *view, float x, float y);
char *rift_view_select_word_at(RiftView *view, float x, float y);
int32_t rift_view_drag_handle(RiftView *view, int32_t end, float x, float y);
char *rift_view_end_drag(RiftView *view);
char *rift_view_select_all(RiftView *view);
void rift_view_clear_selection(RiftView *view);
/* A tap at a point of the view (points): on a command block's header it
 * selects the block or unselects it. Whether it was a header (the tap is
 * taken). */
bool rift_view_select_block_at(RiftView *view, float x, float y);

/* Lines wider than the view: each block's output wraps, or moves sideways
   alone under its header. mode: 0 auto (a table does not wrap, all else
   does), 1 wrap, 2 scroll; asked counts the app's choices: a new count ends
   the blocks' own switches. A tap on a block's switch changes that block.
   Both return the scroll offset that keeps the view's first row
   (switch_wrap_at: -1 off the switches). */
float rift_view_set_long_lines(RiftView *view, uint32_t mode, uint32_t asked);
float rift_view_switch_wrap_at(RiftView *view, float x, float y);
bool rift_view_on_switch(RiftView *view, float x, float y);
/* The index'th switch in view, for a screen reader: its block's command
   (NULL past the last; free with rift_string_free), area[0..4] = left, top,
   right, bottom of where a finger reaches it, and whether long lines wrap. */
char *rift_view_switch(RiftView *view, uint32_t index, float *area, bool *wraps);
/* The block whose output moves sideways under a finger at y: its id, how far
   it is moved, the most it can be (points). False where none does. */
bool rift_view_side_under(RiftView *view, float y, uint64_t *id, float *side, float *most);
void rift_view_set_side(RiftView *view, uint64_t id, float x);
/* How tall the header kept at the view's top is (0: none): a match under it
   is not in sight. */
float rift_view_stuck_height(RiftView *view);
/* The selection grown to whole words (lines false) or whole rows; its
   text, NULL without one. Free with rift_string_free. */
char *rift_view_widen_selection(RiftView *view, bool lines);
bool rift_view_has_selection(RiftView *view);
/* The selection's box in view points: out[0..4] = left, top, right,
   bottom. False (out untouched) without a selection. */
bool rift_view_selection_bounds(RiftView *view, float *out);
/* The platform draws the loupe over a dragged handle (iOS:
   UITextLoupeSession): the core draws none. */
void rift_view_set_system_loupe(RiftView *view, bool on);

/* A full-screen program at its own size: drags and flings are wheel steps
   for it (protocol `scroll`), taps are clicks (`mouse`). */
bool rift_view_wheel_mode(RiftView *view);
/* A full-screen program shows (at its own size or held tall): a pull past
   the document's ends goes to it as wheel steps. */
bool rift_view_alt_screen(RiftView *view);
/* The pane's columns as the computer has them (0 before any): more than the
   fit the phone asked for while the computer's window is in use. */
uint32_t rift_view_pane_cols(RiftView *view);
/* The document row (0 = the oldest history row) a program held tall works
   at, which the view keeps in sight: the cursor's, or a pager's page top
   (its cursor sits in the prompt on the screen's last row). */
uint32_t rift_view_cursor_row(RiftView *view);

/* Links and mouse: the link at a point (OSC 8 or an http(s) URL), and the
   screen cell at a point (row negative in history). */
char *rift_view_link_at(RiftView *view, float x, float y);
void rift_view_screen_cell_at(RiftView *view, float x, float y, int32_t *row, int32_t *col);

/* Screen readers: the rows the view shows, each row's text and frame. A row's
   label is what is drawn for it (a command block's header: its command and
   result), NULL for a row that is not drawn; free with rift_string_free. */
void rift_view_visible_rows(RiftView *view, uint32_t *first, uint32_t *last);
char *rift_view_row_label(RiftView *view, uint32_t row);
char *rift_view_row_text(RiftView *view, uint32_t row);
float rift_view_row_top(RiftView *view, uint32_t row);
/* The bottom of the last drawn row a document row takes (its text wraps). */
float rift_view_row_bottom(RiftView *view, uint32_t row);
float rift_view_row_height(RiftView *view);
/* Keep the place in the document at view point `y` over a new text size or
   width, which wrap the rows again; where it is then, in points from the
   document's top (-1: none kept). */
void rift_view_hold_place(RiftView *view, float y);
float rift_view_place(RiftView *view);
/* The screen's text (not its history): its last `max_rows` rows with text,
   one a line, trailing blanks cut. Free with rift_string_free. */
char *rift_view_screen_text(RiftView *view, uint32_t max_rows);
/* The last screen kept on the phone (src/snapshot.rs): the terminal as a
   snapshot of at most `max_bytes` (null while it holds nothing from the
   computer; free with rift_string_free), and one painted back, checked as
   untrusted, only into a terminal nothing fed yet. */
char *rift_view_snapshot(RiftView *view, uint32_t max_bytes);
bool rift_view_restore(RiftView *view, const uint8_t *data, size_t len);
/* The terminal shows a stored snapshot, nothing from the computer yet. */
bool rift_view_restored(RiftView *view);
/* Where the view rests while it follows the newest output (points from the
   document's top): the last row in use at the view's bottom. The document
   leaves out a shell's blank rows under its prompt, and is as tall as the
   view when its output is shorter. */
float rift_view_follow_offset(RiftView *view);

/* Find: every match of `query` (NULL or empty: none, Find closed), ignoring
   case, across wrapped rows; tinted, the current one solid. find returns
   the count and makes the newest match current; find_refresh looks again
   after output; find_step moves 1 (next) or -1 (previous), round past the
   ends; find_current is the current match's 0-based index; find_bounds its
   box in view points (false without one). */
uint32_t rift_view_find(RiftView *view, const char *query);
uint32_t rift_view_find_refresh(RiftView *view);
void rift_view_find_step(RiftView *view, int32_t delta);
uint32_t rift_view_find_current(RiftView *view);
bool rift_view_find_bounds(RiftView *view, float *out);

/* ---------------------------------------------------------------------------
   Connection (src/ffi_conn.rs): the phone's link to the desktop gateway, on
   the core's own threads. JSON goes both ways: a config in, the app's
   ClientMsg JSON down (rift_conn_send), events up (rift_conn_next_event):
     {"e":"state","state":{…},"answeredBy","lanAddresses","preferredPath",
      "preferredAddress"}   the connection's state
     {"e":"hello","hello":{…}}   the gateway's handshake hello
     {"e":"msg","msg":{…}}       a ServerMsg, as the gateway sent it
     {"e":"stream_unsupported"}  the gateway has no byte stream
     {"e":"echo","what":"input"|"scroll","ms":N}   an input or scroll to the
                                 followed pane's next bytes
     {"e":"pong","ms":N}         one keep-alive's round trip (every pong)
     {"e":"traffic","in":N,"out":N,"frames":N}   since the welcome: wire bytes
                                 received and sent, the followed pane's stream
                                 frames; at most once a second
   A followed pane's bytes never leave the core: they go into the view
   attached to that pane. Every char* returned is freed with
   rift_conn_string_free. A null conn does nothing.
   ------------------------------------------------------------------------- */

typedef struct RiftConn RiftConn;

/* config: {"addresses":[…],"relay":"wss://…"|null,"preferRelay":bool,
   "identity":"<base64url private key>","gatewayKey":"<base64url public key>",
   "hello":{"name","platform","pair"?},"retry":bool}. Null when invalid. */
RiftConn *rift_conn_new(const char *config);
void rift_conn_free(RiftConn *conn);
void rift_conn_start(RiftConn *conn);
void rift_conn_stop(RiftConn *conn);
/* Stops every connection in the process: a new JS runtime calls it before
   making its own, so the ones a reloaded runtime left behind (never freed)
   close their sockets. Their handles stay valid. */
void rift_conn_stop_all(void);
/* Closes without retrying: offline, or in the background. */
void rift_conn_suspend(RiftConn *conn, bool offline);
void rift_conn_restart(RiftConn *conn, bool lan_first);
void rift_conn_reconnect_now(RiftConn *conn);
/* The app came back: an open connection that does not answer within 2 s is
   replaced at once; one that waits to retry tries now. */
void rift_conn_check(RiftConn *conn);
void rift_conn_give_up(RiftConn *conn);
void rift_conn_probe(RiftConn *conn);
void rift_conn_set_probing(RiftConn *conn, bool on);
/* False when not open, over the size limit, or a message the core owns
   (stream, ping). */
bool rift_conn_send(RiftConn *conn, const char *json);
/* The pane to stream; negative stops. */
void rift_conn_follow(RiftConn *conn, int64_t pane);
/* The pane whose full-screen program may be held tall (a coding agent's,
   a pager's); negative: none. Any other program gets the phone's rows. */
void rift_conn_tall_ok(RiftConn *conn, int64_t pane);
/* The pane's bytes go into the terminal this view draws. Call again when
   the view is rebuilt. */
void rift_conn_attach(RiftConn *conn, uint64_t pane, RiftView *view);
void rift_conn_detach(RiftConn *conn, uint64_t pane);
/* The next event, waiting at most timeout_ms; null when none came. */
char *rift_conn_next_event(RiftConn *conn, uint32_t timeout_ms);
/* The attached pane's text digest (16 hex), as the desktop dump's
   term_digest; null when none. */
char *rift_conn_digest(RiftConn *conn, uint64_t pane);
/* {"private","public"} base64url: a new identity key. */
char *rift_conn_new_identity(void);
/* A rift-remote://pair link as JSON; null when invalid. */
char *rift_conn_parse_link(const char *link);
void rift_conn_string_free(char *s);


#ifdef __cplusplus
}
#endif

#endif

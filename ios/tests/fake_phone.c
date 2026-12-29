/* Stands in for Mocida and the phone, so that the program can run anywhere arm64 Linux code
 * does. Reads what happens from stdin, one event a line, and prints what the program does and
 * the texts that are new on the screen:
 *
 *     heard TEXT       a sentence was recognized
 *     tap NAME         the control in front with that name was touched
 *     write TEXT       typed in the message field
 *     field N TEXT     typed in the Nth field of a page; `done N` sends it
 *     slide N          the slider or the switch in front changed; `toggle N V` for the Nth switch
 *     answer TEXT      the model said this (\n is a line) and finished; `part` for a piece
 *     tool NAME ARGS   the model uses a tool: ARGS is name=value;name=value, with | between the
 *                      items of a list. NAME of a server's tool is SERVER/TOOL
 *     step TEXT        a tool that runs without the program, like Jev, starts or ends
 *     used N           how many tokens the conversation takes
 *     idle N           nothing happens for N turns of the animation
 *     front N          whether the app is on the screen
 *     fail KIND TEXT   the model could not answer
 *     post CODE TEXT   anything else of bridge/luna.h
 *     size W H         the window changed
 *     people A|1,B|2   who the contacts have
 *     shot NAME        writes the screen as HTML to the folder LUNA_SHOTS */
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <uikit/native.h>
#include "../bridge/luna.h"

static char *setting(const char *name);

enum { MOST = 1024, LONG_TEXT = 16384 };

typedef struct { int control, value, tag; char text[LONG_TEXT]; } Event;
static Event queue[64], now;
static int queued;
static char people[512], lines[200][3][512];
static int count, width = 390, height = 760, listening;

static void add(int control, int value, int tag, const char *text) {
    if (queued == 64) abort();
    Event *e = &queue[queued++];
    e->control = control;
    e->value = value;
    e->tag = tag;
    snprintf(e->text, sizeof e->text, "%s", text);
}
static void post(int code, const char *text) { add(-4, code, 0, text); }

/* ---- Mocida: the described view and the shown one. It closes a view that breaks its rules,
 * so every state of one is checked with its own function. */
typedef struct {
    UINativeControl tree[MOST];
    UINativeContainerInfo parents[MOST];
    int tags[MOST], controls, flags, material;
} View;
static View views[2];
static int building, ready;

static char *copy(const char *text) { return strdup(text ? text : ""); }
static View *to(void) { return &views[building]; }
static UINativeControl *edit(int c) {
    if (c < 0 || c >= to()->controls) {
        printf("NO CONTROL %d\n", c);
        exit(3);
    }
    return &to()->tree[c];
}
static int ignore_event(void *user, int32_t index, int32_t value, const char *text) {
    (void)user, (void)index, (void)value, (void)text;
    return 0;
}
static void check(void) {
    if (!ready) return;
    View *v = &views[0];
    const UINativeView view = { .title = "MoonFall", .width = 390, .height = 760, .flags = v->flags,
        .material = v->material, .controls = v->tree, .count = v->controls, .onEvent = ignore_event };
    const int bad = UINative_RunTree(&view, v->parents); /* there is no window here: 0, or INVALID */
    if (bad >= 0) return;
    printf("MOCIDA REFUSES THE VIEW (%d) at %dx%d\n", bad, width, height);
    for (int i = 0; i < v->controls; ++i)
        printf("  %d: kind %d in %d at %d,%d %dx%d value %d range %d..%d fit %d color %x of %d [%.40s] [%s]\n", i, v->tree[i].kind,
               v->parents[i].parent, v->tree[i].x, v->tree[i].y, v->tree[i].width, v->tree[i].height, v->tree[i].value,
               v->tree[i].minimum, v->tree[i].maximum, v->tree[i].imageFit, v->tree[i].textColor, v->parents[i].contentHeight,
               v->tree[i].text, v->tree[i].assetPath ? v->tree[i].assetPath : "");
    exit(3);
}

static void clear(View *v) {
    for (int i = 0; i < v->controls; ++i) free((void *)v->tree[i].text), free((void *)v->tree[i].assetPath), free((void *)v->tree[i].fontFamily);
    memset(v, 0, sizeof *v);
}
void UINativeApp_Begin(const char *title, int w, int h, int flags) {
    (void)title, (void)w, (void)h;
    building = 1;
    clear(&views[1]);
    views[1].flags = flags;
}
int UINativeApp_Add(int kind, int parent, const char *text) {
    View *v = to();
    if (!building || parent >= v->controls || v->controls == MOST) abort();
    v->tree[v->controls].kind = kind;
    v->tree[v->controls].text = copy(text);
    v->tree[v->controls].width = v->tree[v->controls].height = 1;
    v->parents[v->controls].parent = parent;
    return v->controls++;
}
void UINativeApp_Material(int m) { to()->material = m; }
void UINativeApp_Animate(int ms) { (void)ms; }
void UINativeApp_Tag(int c, int tag) { edit(c), to()->tags[c] = tag; }
static int typed(int kind) { return kind == UI_NATIVE_INPUT || kind == UI_NATIVE_TEXTAREA; }
static int show(int next) {
    for (int i = 0; next && i < views[1].controls && i < views[0].controls; ++i) {
        UINativeControl *a = &views[0].tree[i], *b = &views[1].tree[i];
        if (a->kind != b->kind || views[0].parents[i].parent != views[1].parents[i].parent || !typed(a->kind)) continue;
        free((void *)b->text);
        b->text = copy(a->text);
    }
    clear(&views[0]);
    views[0] = views[1];
    memset(&views[1], 0, sizeof views[1]);
    building = 0;
    ready = 1;
    return 1;
}
int UINativeApp_Show(void) { return printf("  = screen\n"), show(0); }
int UINativeApp_Renew(void) { return show(1); }
void UINativeApp_Place(int c, int x, int y, int w, int h) {
    UINativeControl *at = edit(c);
    if (x < 0 || y < 0 || w < 1 || h < 1) {
        printf("BAD PLACE %d (kind %d, %s): %d %d %d %d\n", c, at->kind, at->text, x, y, w, h);
        exit(3);
    }
    at->x = x, at->y = y, at->width = w, at->height = h;
}
static void replace(const char **slot, const char *text) { free((void *)*slot), *slot = copy(text); }
void UINativeApp_Text(int c, const char *text) { replace(&edit(c)->text, text); }
void UINativeApp_Value(int c, int v) { edit(c)->value = v; }
void UINativeApp_Range(int c, int a, int b) { edit(c)->minimum = a, edit(c)->maximum = b; }
void UINativeApp_Font(int c, int s, int b) { edit(c)->fontSize = s, edit(c)->bold = b; }
void UINativeApp_Family(int c, const char *f) { replace(&edit(c)->fontFamily, f); }
void UINativeApp_Color(int c, int64_t v) { edit(c)->textColor = (uint32_t)v; }
void UINativeApp_Asset(int c, const char *p, int f) { edit(c)->imageFit = f, replace(&edit(c)->assetPath, p); }
void UINativeApp_Fill(int c, int m, int64_t a, int64_t b, int r) {
    UINativeControl *at = edit(c);
    at->imageFit = m, at->textColor = (uint32_t)a, at->value = (int32_t)(uint32_t)b, at->minimum = r;
}
void UINativeApp_Glass(int c, int r, int64_t tint) {
    const UINativeRegionStyle style = { .material = UI_NATIVE_MATERIAL_GLASS, .tint = (uint32_t)tint, .radius = (float)r };
    if (edit(c)->kind != UI_NATIVE_MATERIAL_REGION || !UINative_InitMaterialRegion(edit(c), &style)) abort();
}
void UINativeApp_Document(int c, int h) { edit(c), to()->parents[c].contentHeight = h; }
int UINativeApp_Width(void) { return width; }
int UINativeApp_Height(void) { return height; }
int UINativeApp_EventValue(void) { return now.value; }
int UINativeApp_EventTag(void) { return now.tag; }
const char *UINativeApp_EventText(void) { return now.text; }

/* About as wide as the system font: enough to see that a layout holds. */
static void measure(int c, int w, int *across, int *down) {
    const UINativeControl *at = edit(c);
    const int size = at->fontSize ? at->fontSize : 16, area = at->kind == UI_NATIVE_TEXTAREA;
    const int each = at->fontFamily && *at->fontFamily ? size * 602 : size * (at->bold ? 590 : 550);
    const int room = (area ? w - 22 : w) * 1000;
    int here = 0, most = 0, rows = 1;
    for (const char *s = at->text; *s; ++s) {
        if ((*s & 0xc0) == 0x80) continue;
        if (*s == '\n') { ++rows, here = 0; continue; }
        if (here + each > room) ++rows, here = 0;
        here += each;
        if (here > most) most = here;
    }
    *across = most / 1000 + 1;
    *down = rows * (size * 1194 / 1000 + 1) + (area ? 20 : 0);
}
int UINativeApp_TextWidth(int c, int w) { int a, b; return measure(c, w, &a, &b), a; }
int UINativeApp_TextHeight(int c, int w) { int a, b; return measure(c, w, &a, &b), b; }

/* ---- what a person sees */

static int shown_at(const View *v, int i, int *x, int *y) {
    *x = v->tree[i].x, *y = v->tree[i].y;
    const int parent = v->parents[i].parent;
    if (parent >= 0) *x += v->tree[parent].x, *y += v->tree[parent].y;
    return *x < width;
}
static char seen[MOST][LONG_TEXT];
static int seen_count;
static void tell_screen(void) {
    static char next[MOST][LONG_TEXT];
    const View *v = &views[0];
    int n = 0, x, y;
    for (int i = 0; i < v->controls; ++i) {
        const UINativeControl *c = &v->tree[i];
        if ((c->kind != UI_NATIVE_TEXT && !typed(c->kind) && c->kind != UI_NATIVE_TOGGLE) || !*c->text || !shown_at(v, i, &x, &y)) continue;
        snprintf(next[n], LONG_TEXT, "%s", c->kind == UI_NATIVE_INPUT && c->value ? "(secret)" : c->text);
        int old = 0;
        for (int j = 0; j < seen_count && !old; ++j) old = !strcmp(seen[j], next[n]);
        for (int j = 0; j < n && !old; ++j) old = !strcmp(next[j], next[n]);
        if (!old) printf("    %s\n", next[n]);
        ++n;
    }
    memcpy(seen, next, sizeof seen);
    seen_count = n;
}

static void html_text(FILE *f, const char *s) {
    for (; *s; ++s) *s == '<' ? fputs("&lt;", f) : *s == '&' ? fputs("&amp;", f) : fputc(*s, f);
}
static void draw_html(FILE *f, const View *v, int parent) {
    for (int i = 0; i < v->controls; ++i) {
        const UINativeControl *c = &v->tree[i];
        if (v->parents[i].parent != parent) continue;
        const char *ink = v->flags & UI_NATIVE_DARK ? "#f1f5fb" : "#182436", *surface = v->flags & UI_NATIVE_DARK ? "#202c40" : "#fff";
        fprintf(f, "<div style='position:absolute;left:%dpx;top:%dpx;width:%dpx;height:%dpx;box-sizing:border-box;", c->x, c->y, c->width, c->height);
        const unsigned a = c->textColor, b = (unsigned)c->value;
        const int size = c->fontSize ? c->fontSize : 16;
        if (c->kind == UI_NATIVE_RECTANGLE) {
            if (c->imageFit == UI_NATIVE_FILL_GLOW) {
                fprintf(f, "border-radius:%dpx' class=glow data-depth=%d></div>\n", c->minimum, c->textColor);
                continue;
            }
            fprintf(f, "border-radius:%dpx;background:", c->minimum);
            if (c->imageFit == 2) fprintf(f, "linear-gradient(#%06x%02x,#%06x%02x)'>", a & 0xffffff, a >> 24, b & 0xffffff, b >> 24);
            else fprintf(f, "#%06x%02x'>", a & 0xffffff, a >> 24);
        } else if (c->kind == UI_NATIVE_MATERIAL_REGION) {
            fprintf(f, "border-radius:%dpx' class='glass %s'>", c->minimum / 16, v->flags & UI_NATIVE_DARK ? "dark" : "");
        } else if (c->kind == UI_NATIVE_SCROLL) {
            fprintf(f, "overflow:hidden'><div %s style='position:absolute;inset:0;overflow:auto;scrollbar-width:none'>", c->maximum ? "class=end" : "");
            fprintf(f, "<div style='position:relative;height:%dpx'>", v->parents[i].contentHeight);
            draw_html(f, v, i);
            fputs("</div></div>", f);
        } else if (c->kind == UI_NATIVE_IMAGE) {
            if (!strncmp(c->assetPath, "system:", 7))
                fprintf(f, "color:#%06x' class=sf data-name='%s' data-size=%d>", a ? a & 0xffffff : 0x888888, c->assetPath + 7, c->width);
            /* The marks are white. */
            else if (a) fprintf(f, "filter:brightness(%d%%)'><img src='file://%s' style='width:100%%'>", (a >> 8 & 255) * 100 / 255, c->assetPath);
            else fprintf(f, "'><img src='file://%s' style='width:100%%;height:100%%;object-fit:%s'>", c->assetPath, c->imageFit ? "cover" : "contain");
        } else if (c->kind == UI_NATIVE_MOUSE_AREA) {
            fputs("'>", f);
        } else if (c->kind == UI_NATIVE_TOGGLE) {
            fprintf(f, "color:%s;font-size:%dpx;line-height:%dpx'>%s<i class='switch %s'></i>", ink, size, c->height, c->text, c->value ? "on" : "");
        } else if (c->kind == UI_NATIVE_PROGRESS) {
            const int line = c->width / 8 > 2 ? c->width / 8 : 2;
            fprintf(f, "border-radius:50%%;background:conic-gradient(#%06x %d%%,#%06x38 0);mask:radial-gradient(closest-side,transparent calc(100%% - %dpx),#000 0)'>",
                    a & 0xffffff, c->value, a & 0xffffff, line);
        } else if (c->kind == UI_NATIVE_SLIDER) {
            fprintf(f, "'><input type=range style='width:100%%;margin-top:12px' value=%d>", c->value);
        } else if (c->kind == UI_NATIVE_SPINNER) {
            fputs("border:3px solid #789;border-radius:50%'>", f);
        } else {
            const int area = typed(c->kind), empty = area && !*c->text;
            if (area) fprintf(f, "background:%s;border-radius:10px;padding:%s;", c->kind == UI_NATIVE_TEXTAREA ? "none" : surface, c->kind == UI_NATIVE_INPUT ? "12px 10px" : "10px 11px");
            if (empty) fputs("color:#9aa8c2;", f);
            else if (c->textColor) fprintf(f, "color:#%06x;", a & 0xffffff);
            else fprintf(f, "color:%s;", ink);
            fprintf(f, "font:%d %dpx/1.19 %s;text-align:%s;white-space:%s;overflow:hidden;text-overflow:ellipsis' %s>", c->bold ? 600 : 400, size,
                    c->fontFamily && *c->fontFamily ? "Menlo,Consolas,monospace" : "-apple-system,Segoe UI,sans-serif",
                    !area && (c->value & 1) ? "center" : !area && (c->value & 2) ? "right" : "left",
                    area || (c->value & 4) ? "pre-wrap" : "nowrap", !area && (c->value & 8) ? "class=md" : "");
            html_text(f, empty ? c->assetPath : c->text);
        }
        fputs("</div>\n", f);
    }
}
static void shot(const char *name) {
    const char *folder = getenv("LUNA_SHOTS");
    if (!folder) return;
    char path[600];
    snprintf(path, sizeof path, "%s/%s.html", folder, name);
    FILE *f = fopen(path, "w");
    if (!f) return;
    fprintf(f, "<!doctype html><meta charset=utf-8><link rel=stylesheet href=shot.css><body style='margin:0'><div id=phone style='position:relative;overflow:hidden;width:%dpx;height:%dpx'>", width, height);
    draw_html(f, &views[0], -1);
    fputs("</div><script src=shot.js></script>", f);
    fclose(f);
}

/* ---- the events */

static int find(const char *name) {
    const View *v = &views[0];
    int x, y;
    for (int i = v->controls - 1; i >= 0; --i) {
        const int kind = v->tree[i].kind;
        if (kind != UI_NATIVE_MOUSE_AREA && kind != UI_NATIVE_BUTTON && !(kind == UI_NATIVE_IMAGE && v->tree[i].value == 1)) continue;
        if (!strcmp(v->tree[i].text, name) && shown_at(v, i, &x, &y)) return i;
    }
    printf("NOTHING CALLED %s\n", name);
    for (int i = 0; i < v->controls; ++i)
        if (v->tree[i].kind == UI_NATIVE_MOUSE_AREA && shown_at(v, i, &x, &y)) printf("  %s\n", v->tree[i].text);
    exit(3);
}
static int nth(int kind, int n) {
    for (int i = 0; i < views[0].controls; ++i)
        if (views[0].tree[i].kind == kind && n-- == 0) return i;
    printf("NO SUCH FIELD\n");
    exit(3);
}
static int event(int control, int value, const char *text) {
    now.control = control;
    now.value = value;
    now.tag = control >= 0 ? views[0].tags[control] : 0;
    snprintf(now.text, sizeof now.text, "%s", text);
    if (control >= 0 && typed(views[0].tree[control].kind) && !value) replace(&views[0].tree[control].text, text);
    return control;
}
static void model_says(const char *text, int whole);
static void model_uses(char *name);
static void step(const char *name);
static void in_front_is(int front);
static int used, waits, compacting;
static int32_t test_seconds = 94521600;

int UINativeApp_Next(int ms) {
    static int idle, wait;
    check();
    if (queued) {
        now = queue[0];
        memmove(queue, queue + 1, sizeof(Event) * --queued);
        return now.control;
    }
    if (wait) return --wait, event(-1, 0, "");
    /* The animation also runs between two events. */
    if (ms >= 0 && ++idle % 3) return event(-1, 0, "");
    tell_screen();
    char line[LONG_TEXT];
    do {
        if (!fgets(line, sizeof line, stdin)) return -3;
        line[strcspn(line, "\r\n")] = 0;
    } while (!*line || *line == '#');
    char *rest = strchr(line, ' ');
    if (rest) *rest++ = 0;
    else rest = line + strlen(line);
    if (strcmp(line, "shot")) printf("> %s %s\n", line, rest);
    for (char *s = rest; (s = strstr(s, "\\n")); ) *s = '\n', memmove(s + 1, s + 2, strlen(s + 2) + 1);
    if (!strcmp(line, "advance-seconds")) {
        test_seconds += atoi(rest);
        return event(-1, 0, "");
    }
    if (!strcmp(line, "expect-label")) {
        const View *v = &views[0];
        for (int i = 0; i < v->controls; ++i) {
            const UINativeControl *c = &v->tree[i];
            if (c->kind == UI_NATIVE_TEXT && c->text && !strcmp(c->text, rest))
                return event(-1, 0, "");
        }
        fprintf(stderr, "missing label %s\n", rest);
        exit(1);
    }
    if (!strcmp(line, "expect-timeout")) {
        if (ms != atoi(rest)) {
            fprintf(stderr, "expected timeout %s, got %d\n", rest, ms);
            exit(1);
        }
        return event(-1, 0, "");
    }
    if (!strcmp(line, "heard")) {
        if (!listening) printf("NOT LISTENING\n");
        listening = 0;
        return event(-4, LUNA_HEARD, rest);
    }
    if (!strcmp(line, "tap")) return event(find(rest), 1, "");
    if (!strcmp(line, "write")) return event(nth(UI_NATIVE_TEXTAREA, 0), 0, rest);
    if (!strcmp(line, "field")) return event(nth(UI_NATIVE_INPUT, atoi(rest)), 0, strchr(rest, ' ') + 1);
    if (!strcmp(line, "done")) return event(nth(UI_NATIVE_INPUT, atoi(rest)), 1, "");
    if (!strcmp(line, "slide")) return event(nth(UI_NATIVE_SLIDER, 0), atoi(rest), "");
    if (!strcmp(line, "switch")) return event(nth(UI_NATIVE_TOGGLE, 0), atoi(rest), "");
    if (!strcmp(line, "toggle")) return event(nth(UI_NATIVE_TOGGLE, atoi(rest)), atoi(strchr(rest, ' ')), "");
    if (!strcmp(line, "tool")) return model_uses(rest), UINativeApp_Next(ms);
    if (!strcmp(line, "step")) return step(rest), event(-4, LUNA_STEP, rest);
    if (!strcmp(line, "idle")) return wait = atoi(rest), event(-1, 0, "");
    if (!strcmp(line, "used")) return used = atoi(rest), event(-2, 0, "");
    if (!strcmp(line, "answer")) return model_says(rest, 1), UINativeApp_Next(ms);
    if (!strcmp(line, "part")) return model_says(rest, 0), UINativeApp_Next(ms);
    if (!strcmp(line, "post")) {
        if (!strcmp(rest, "27 done")) strcpy(setting("key.chatgpt"), "account"), strcpy(setting("chatgpt.email"), "ana@example.com");
        const int code = atoi(rest);
        rest = strchr(rest, ' ');
        return event(-4, code, rest ? rest + 1 : "");
    }
    if (!strcmp(line, "size")) return sscanf(rest, "%d %d", &width, &height), event(-2, 0, "");
    if (!strcmp(line, "front")) return in_front_is(atoi(rest)), event(-1, 0, "");
    if (!strcmp(line, "people")) return snprintf(people, sizeof people, "%s", rest), event(-1, 0, "");
    if (!strcmp(line, "shot")) return shot(rest), event(-1, 0, "");
    if (!strcmp(line, "fail")) {
        extern char trouble[];
        char *text = strchr(rest, ' ');
        if (text) *text++ = 0;
        model_says("", -1);
        snprintf(trouble, 512, "%s", text ? text : "");
        return event(-4, LUNA_ASK_FAILED, rest);
    }
    printf("BAD LINE\n");
    exit(3);
}

/* ---- the phone */

static void fill(const char *list) {
    count = 0;
    while (*list && count < 200) {
        lines[count][0][0] = lines[count][1][0] = lines[count][2][0] = 0;
        sscanf(list, "%127[^|]|%127[^,|]|%127[^,]", lines[count][0], lines[count][1], lines[count][2]);
        ++count;
        list = strchr(list, ',');
        if (!list) break;
        ++list;
    }
}

const char *luna_text(const char *name);
int32_t luna_language(void) {
    const char *chosen = luna_text("language");
    return *chosen ? !strcmp(chosen, "en") : getenv("LUNA_ENGLISH") != NULL;
}
const char *luna_locale(void) { return luna_language() ? "en" : "pt-BR"; }
const char *luna_translate(const char *source, const char *fallback) { return luna_language() ? fallback : source; }
int32_t luna_date(void) { return 20261228; }
int32_t luna_minute(void) { return 600; }
const char *luna_asset(const char *name) {
    static char path[512];
    snprintf(path, sizeof path, "%s/%s", getenv("LUNA_ASSETS"), name);
    FILE *file = fopen(path, "rb");
    if (!file) {
        printf("NO FILE %s\n", name);
        exit(3);
    }
    fclose(file);
    return path;
}
void luna_listen(void) { listening = 1; printf("  listen\n"); }
void luna_listen_stop(void) { listening = 0; printf("  stop listening\n"); post(LUNA_SILENCE, ""); }
void luna_say(const char *text) { printf("  say: %s\n", text); post(LUNA_SPOKEN, ""); }
void luna_say_more(const char *text) { printf("  say more: %s\n", text); post(LUNA_SPOKEN, ""); }
int32_t luna_voices(void) { fill("v1|Luciana,v2|Felipe"); return count; }
void luna_hush(void) { listening = 0; }
void luna_contacts(const char *name) { printf("  contacts: %s\n", name); fill(people); post(LUNA_CONTACTS, ""); }
void luna_call(const char *number) { printf("  CALL %s\n", number); }
void luna_message(const char *number, const char *text, int32_t whatsapp) { printf("  MESSAGE %s [%s] %d\n", number, text, whatsapp); }
void luna_event(const char *title, int32_t date, int32_t minute) { printf("  EVENT [%s] %d %d\n", title, date, minute); post(LUNA_SAVED, "event"); }
void luna_event_undo(void) { printf("  UNDO\n"); post(LUNA_SAVED, "undone"); }
void luna_agenda(int32_t date, int32_t days) { printf("  AGENDA %d %d\n", date, days); fill("09:00|Dentista|2026-12-28,14:30|Reunião|2026-12-29"); post(LUNA_EVENTS, ""); }
void luna_reminders(void) { printf("  REMINDERS\n"); fill("2026-12-29 09:00|Pagar a luz,|Ligar para o banco"); post(LUNA_EVENTS, ""); }
static int marked[200];
static int marks(void) { int n = 0; for (int i = 0; i < 200; ++i) if (marked[i] > n) n = marked[i]; return n; }
int32_t luna_photo_marked(int32_t index) { return marked[index]; }
void luna_photo_mark(int32_t index) {
    if (index < 0) { memset(marked, 0, sizeof marked); return; }
    const int was = marked[index];
    if (!was) { marked[index] = marks() + 1; return; }
    marked[index] = 0;
    for (int i = 0; i < 200; ++i) if (marked[i] > was) --marked[i];
}
void luna_photos_send(const char *number, const char *text) {
    printf("  SEND PHOTOS to [%s] [%s]:", number, text);
    for (int n = 1; n <= marks(); ++n) for (int i = 0; i < 200; ++i) if (marked[i] == n) printf(" %d", i + 1);
    printf("\n");
    luna_photo_mark(-1);
}
static int in_front = 1;
void luna_stay_on(int32_t on) { printf("  stay on %d\n", on); }
int32_t luna_in_front(void) { return in_front; }
static void in_front_is(int front) { in_front = front; }
void luna_island(int32_t state, const char *text, int32_t alert) { printf("  island %d [%s] %d\n", state, text, alert); }
void luna_remind(const char *title, int32_t date, int32_t minute) { printf("  REMIND [%s] %d %d\n", title, date, minute); post(LUNA_SAVED, "reminder"); }
void luna_timer(const char *title, int32_t seconds) { printf("  TIMER [%s] %d\n", title, seconds); post(LUNA_SAVED, "timer"); }
void luna_alarm(const char *title, int32_t date, int32_t minute) { printf("  ALARM [%s] %d %d\n", title, date, minute); post(LUNA_SAVED, "timer"); }
void luna_photos(const char *concepts, int32_t month, int32_t year) {
    printf("  PHOTOS [%s] %d %d\n", concepts, month, year);
    post(LUNA_SEARCHING, "10/20");
    fill("|1,|2,|3,|4,|5,|6,|7,|8");
    for (int i = 0; i < count; ++i) {
        snprintf(lines[i][1], sizeof lines[i][1], "%d", i + 1);
        snprintf(lines[i][0], sizeof lines[i][0], "%s", luna_asset("luna/talk-0.png"));
    }
    post(LUNA_PHOTOS, "");
}
void luna_photo_open(int32_t index) { printf("  OPEN PHOTO %d\n", index); post(LUNA_PHOTO, luna_asset("luna/talk-0.png")); }
void luna_photo_share(void) { printf("  SHARE\n"); }
void luna_camera(void) { printf("  CAMERA\n"); }
int32_t luna_torch(int32_t on) { printf("  TORCH %d\n", on); return 1; }
int32_t luna_battery(void) { return 73; }
void luna_brightness(int32_t percent) { printf("  BRIGHTNESS %d\n", percent); }
void luna_open(const char *address, const char *text) { printf("  OPEN %s [%s]\n", address, text); }
int32_t luna_count(void) { return count; }
const char *luna_line(int32_t index, int32_t part) {
    if (index < 0 || index >= count || part < 0 || part > 2) {
        printf("NO LINE %d\n", index);
        exit(3);
    }
    return lines[index][part];
}

/* ---- settings and keys */

static struct { char name[64], value[512]; } settings[128];
static int setting_count;
static char *setting(const char *name) {
    for (int i = 0; i < setting_count; ++i)
        if (!strcmp(settings[i].name, name)) return settings[i].value;
    if (setting_count == 128) abort();
    snprintf(settings[setting_count].name, 64, "%.63s", name);
    return settings[setting_count++].value;
}
const char *luna_text(const char *name) { return setting(name); }
void luna_set_text(const char *name, const char *value) { printf("  set %s = %s\n", name, value); snprintf(setting(name), 512, "%s", value); }
int32_t luna_number(const char *name, int32_t otherwise) { const char *v = setting(name); return *v ? atoi(v) : otherwise; }
void luna_set_number(const char *name, int32_t value) { char text[16]; snprintf(text, 16, "%d", value); luna_set_text(name, text); }
void luna_refresh_quota(const char *provider) { (void)provider; }
int32_t luna_has_key(const char *provider) { char name[64]; snprintf(name, 64, "key.%s", provider); return *setting(name) != 0; }
int32_t luna_set_key(const char *provider, const char *key) {
    char name[64];
    snprintf(name, 64, "key.%s", provider);
    printf("  %s key of %s\n", *key ? "keep the" : "forget the", provider);
    snprintf(setting(name), 512, "%s", key);
    return 1;
}
void luna_sign_in(void) { printf("  sign in to ChatGPT\n"); }
void luna_sign_out(void) { printf("  sign out of ChatGPT\n"); *setting("key.chatgpt") = *setting("chatgpt.email") = 0; }
int32_t luna_dark(void) { return getenv("LUNA_LIGHT") == NULL; }

/* ---- conversations */

typedef struct { int role, steps, outside; char *text, provider[32], model[96], step[16][96]; } Turn;
typedef struct { char title[256], own[12][2][1024]; int date, turns, from, owns; Turn turn[400]; } Chat;
static Chat *chats[64], *current;
static int chat_count;
static Chat *asked;
static int answering;
static char asked_provider[32], asked_model[96];
char trouble[512];

static Chat *open_chat(void) {
    if (!current) current = calloc(1, sizeof *current), current->date = 20261228;
    return current;
}
static void touched(Chat *chat) {
    int at = 0;
    while (at < chat_count && chats[at] != chat) ++at;
    if (at == chat_count) {
        if (chat_count == 64) abort();
        ++chat_count;
    }
    memmove(chats + 1, chats, sizeof *chats * at);
    chats[0] = chat;
}
int32_t luna_chats(void) { return chat_count; }
const char *luna_chat_title(int32_t i) { return i >= 0 && i < chat_count ? chats[i]->title : ""; }
int32_t luna_chat_date(int32_t i) { return chats[i]->date; }
int32_t luna_chat_current(void) {
    for (int i = 0; i < chat_count; ++i) if (chats[i] == current) return i;
    return -1;
}
void luna_chat_new(void) { current = NULL; }
void luna_chat_open(int32_t i) { if (i >= 0 && i < chat_count) current = chats[i]; }
void luna_chat_rename(int32_t i, const char *title) {
    printf("  name chat %d: %s\n", i, title);
    if (i >= 0 && i < chat_count) snprintf(chats[i]->title, 256, "%s", title);
}
void luna_chat_delete(int32_t i) {
    printf("  delete chat %d\n", i);
    if (chats[i] == current) current = NULL;
    memmove(chats + i, chats + i + 1, sizeof *chats * (--chat_count - i));
}
void luna_chats_delete(void) { printf("  delete every chat\n"); chat_count = 0, current = NULL; }
int32_t luna_turns(void) { return open_chat()->turns; }
int32_t luna_turn_role(int32_t i) { return i >= 0 && i < open_chat()->turns ? current->turn[i].role : 0; }
const char *luna_turn_text(int32_t i) { return i >= 0 && i < open_chat()->turns ? current->turn[i].text : ""; }
const char *luna_turn_provider(int32_t i) { return i >= 0 && i < open_chat()->turns ? current->turn[i].provider : ""; }
const char *luna_turn_model(int32_t i) { return i >= 0 && i < open_chat()->turns ? current->turn[i].model : ""; }
const char *luna_chat_provider(int32_t i) {
    for (int j = chats[i]->turns - 1; j >= 0; --j) if (*chats[i]->turn[j].provider) return chats[i]->turn[j].provider;
    return "";
}
static void turn_add(Chat *chat, int role, const char *text) {
    if (chat->turns == 400) abort();
    chat->turn[chat->turns] = (Turn){ .role = role };
    chat->turn[chat->turns++].text = copy(text);
    touched(chat);
}
void luna_turn_add(int32_t role, const char *text) { turn_add(open_chat(), role, text); }
int32_t luna_turn_steps(int32_t i) { return i >= 0 && i < open_chat()->turns ? current->turn[i].steps : 0; }
const char *luna_turn_step(int32_t i, int32_t s) { return s >= 0 && s < luna_turn_steps(i) ? current->turn[i].step[s] : ""; }
int32_t luna_turn_outside(int32_t i) { return i >= 0 && i < open_chat()->turns && current->turn[i].outside; }
static char *own(const char *name) {
    Chat *chat = open_chat();
    for (int i = 0; i < chat->owns; ++i) if (!strcmp(chat->own[i][0], name)) return chat->own[i][1];
    if (chat->owns == 12) abort();
    strcpy(chat->own[chat->owns][0], name);
    return chat->own[chat->owns++][1];
}
const char *luna_chat_text(const char *name) { return own(name); }
void luna_chat_set_text(const char *name, const char *value) { snprintf(own(name), 1024, "%s", value); }
void luna_turns_cut(int32_t n) { printf("  cut at %d\n", n); if (n < open_chat()->turns) current->turns = n; }

void luna_ask(const char *provider, int32_t wire, const char *base, const char *model, const char *effort, const char *system) {
    printf("  ASK %s %d %s %s [%s] %zu: %s\n", provider, wire, base, model, effort, strlen(system) / 100, current->turn[current->turns - 1].text);
    if (getenv("LUNA_SYSTEM")) printf("  %s\n", system);
    asked = current;
    waits = 0;
    snprintf(asked_provider, sizeof asked_provider, "%s", provider);
    snprintf(asked_model, sizeof asked_model, "%s", model);
    answering = 1;
}
void luna_ask_stop(void) { if (asked) printf("  stop asking\n"); asked = NULL; waits = compacting = 0; }
int32_t luna_asking(void) { return !asked ? 0 : asked == current ? 1 : 2; }
static Turn *answer_turn(void) {
    if (!asked) {
        printf("NOBODY ASKED\n");
        exit(3);
    }
    Turn *turn;
    if (answering) turn_add(asked, LUNA_ROLE_LUNA, "");
    turn = &asked->turn[asked->turns - 1];
    if (answering) strcpy(turn->provider, asked_provider), strcpy(turn->model, asked_model);
    answering = 0;
    return turn;
}
static void step(const char *name) {
    if (!*name) return;
    Turn *turn = answer_turn();
    if (turn->steps < 16) snprintf(turn->step[turn->steps++], 96, "%s", name);
}
static void model_says(const char *text, int whole) {
    if (compacting && whole > 0) {
        compacting = 0;
        for (int i = 0; i < asked->turns; ++i) if (asked->turn[i].role == LUNA_ROLE_PERSON) asked->from = i;
        asked = NULL;
        used = 900;
        post(LUNA_COMPACTED, "");
        return;
    }
    if (!asked) {
        printf("NOBODY ASKED\n");
        exit(3);
    }
    Chat *chat = asked;
    if (*text) {
        Turn *turn = answer_turn();
        char *next = malloc(strlen(turn->text) + strlen(text) + 1);
        strcat(strcpy(next, turn->text), text);
        free(turn->text);
        turn->text = next;
        post(LUNA_ANSWER, "");
    }
    if (!whole) return;
    asked = NULL;
    if (whole > 0) post(chat == current ? LUNA_ANSWERED : LUNA_ANSWER, "");
}
/* ---- the tools */

static char uses[128], told_args[4096];
static int offered;
void luna_tool(const char *name, const char *about, const char *schema) {
    if (!*name || !*about || *schema != '{' || strlen(name) > 64) printf("BAD TOOL %s\n", name), exit(3);
    if (getenv("LUNA_SYSTEM")) printf("  tool %s %s\n", name, schema);
    ++offered;
}
static void model_uses(char *name) {
    char *args = strchr(name, ' ');
    if (args) *args++ = 0;
    answer_turn();
    if (!offered) printf("NO TOOLS WERE OFFERED\n"), exit(3);
    if (waits) printf("A TOOL STILL WAITS\n"), exit(3);
    snprintf(uses, sizeof uses, "%s", name);
    snprintf(told_args, sizeof told_args, "%s", args ? args : "");
    waits = 1;
    post(LUNA_TOOL_ASKS, "");
}
const char *luna_tool_arg(const char *name) {
    static char value[4096];
    const size_t size = strlen(name);
    for (const char *s = told_args; waits && *s; ) {
        const char *end = strchrnul(s, ';');
        if (!strncmp(s, name, size) && s[size] == '=') {
            snprintf(value, sizeof value, "%.*s", (int)(end - s - size - 1), s + size + 1);
            for (char *c = value; *c; ++c) if (*c == '|') *c = '\n';
            return value;
        }
        s = *end ? end + 1 : end;
    }
    return "";
}
const char *luna_row(const char *list, int32_t index, const char *field);
int32_t luna_rows(const char *list);
const char *luna_tool_asked(int32_t part) {
    static char name[128];
    char *slash = strchr(uses, '/');
    if (!waits) return "";
    if (part == 2) return told_args;
    if (!slash) return part == 1 ? uses : "";
    if (part == 1) return slash + 1;
    snprintf(name, sizeof name, "%.*s", (int)(slash - uses), uses);
    if (part == 0) return name;
    for (int i = 0; i < luna_rows("servers"); ++i) if (!strcmp(luna_row("servers", i, "name"), name)) return luna_row("servers", i, "id");
    return "";
}
static int answered_tool(void) {
    if (!waits) printf("NO TOOL WAITS\n");
    const int was = waits && asked;
    waits = 0;
    return was;
}
void luna_tool_answer(int32_t yes) {
    if (!answered_tool()) return;
    printf("  tool %s: %s\n", uses, yes ? "allowed" : "refused");
    if (yes) step(uses), asked->turn[asked->turns - 1].outside = 1;
}
void luna_tool_result(const char *text, int32_t failed) {
    if (!answered_tool()) return;
    printf("  tool %s %s: %s\n", uses, failed ? "failed" : "gave", text);
    char name[140];
    snprintf(name, sizeof name, "phone/%s", uses);
    step(name);
}
void luna_tool_end(const char *question) { if (answered_tool()) model_says(question, 1); }
void luna_tool_page(const char *address) {
    if (!answered_tool()) return;
    printf("  READ %s\n", address);
    step("phone/read_page");
    asked->turn[asked->turns - 1].outside = 1;
}
int32_t luna_context_part(int32_t index) { return index == 6 ? 40 * open_chat()->turns : 0; }
int32_t luna_context_used(void) { return used ? used : 3500 + 40 * open_chat()->turns; }
int32_t luna_window(const char *provider, const char *model) { (void)provider, (void)model; return 0; }
int32_t luna_compacted(void) { return open_chat()->from; }
int32_t luna_compact(const char *provider, int32_t wire, const char *base, const char *model) {
    int last = 0;
    (void)wire, (void)base;
    for (int i = 0; i < open_chat()->turns; ++i) if (current->turn[i].role == LUNA_ROLE_PERSON) last = i;
    if (last <= current->from) return 0;
    printf("  COMPACT %s %s\n", provider, model);
    asked = current, compacting = 1;
    return 1;
}
void luna_option(const char *about) { printf("  option %s\n", about); }
void luna_pick(void) { printf("  PICK\n"); }
void luna_pick_stop(void) { printf("  stop picking\n"); }

/* ---- lists that the person edits */

static struct { char list[16], id[16], field[8][16], value[8][512]; } rows[64];
static int row_count;
static int row_at(const char *list, int index) {
    for (int i = 0; i < row_count; ++i) if (!strcmp(rows[i].list, list) && index-- == 0) return i;
    return -1;
}
int32_t luna_rows(const char *list) { int n = 0; while (row_at(list, n) >= 0) ++n; return n; }
const char *luna_row(const char *list, int32_t index, const char *field) {
    const int at = row_at(list, index);
    if (at < 0) return "";
    if (!strcmp(field, "id")) return rows[at].id;
    for (int i = 0; i < 8; ++i) if (!strcmp(rows[at].field[i], field)) return rows[at].value[i];
    return "";
}
void luna_row_set(const char *list, int32_t index, const char *field, const char *value) {
    static int ids;
    printf("  %s %d: %s = %s\n", list, index, field, value);
    int at = row_at(list, index), i = 0;
    if (at < 0) {
        if (index != luna_rows(list) || row_count == 64) abort();
        at = row_count++;
        memset(&rows[at], 0, sizeof rows[at]);
        snprintf(rows[at].list, 16, "%s", list);
        snprintf(rows[at].id, 16, "id%d", ++ids);
    }
    while (i < 7 && *rows[at].field[i] && strcmp(rows[at].field[i], field)) ++i;
    snprintf(rows[at].field[i], 16, "%s", field);
    snprintf(rows[at].value[i], 512, "%s", value);
}
void luna_row_delete(const char *list, int32_t index) {
    const int at = row_at(list, index);
    printf("  delete %s %d\n", list, index);
    if (at >= 0) memmove(rows + at, rows + at + 1, sizeof *rows * (--row_count - at));
}
int32_t luna_server_key(int32_t index, const char *token) { if (*token) printf("  token of server %d\n", index); return 0; }
void luna_server_check(int32_t index) {
    printf("  CHECK %s\n", luna_row("servers", index, "url"));
    fill("web_search|Searches the web,web_fetch|Reads a page");
    post(LUNA_TOOLS, "");
}

void luna_models(const char *provider, int32_t wire, const char *base) {
    printf("  MODELS %s %d %s\n", provider, wire, base);
    fill("claude-opus-5-6|Claude Opus 5.6,claude-sonnet-5-6|Claude Sonnet 5.6,claude-haiku-5-5|Claude Haiku 5.5");
    post(LUNA_MODELS, "");
}
const char *luna_problem(void) { return trouble; }

static char held[LUNA_HOLDS][LONG_TEXT];
void luna_hold(int32_t place, const char *text) {
    if (place < 0 || place >= LUNA_HOLDS) abort();
    snprintf(held[place], LONG_TEXT, "%s", text);
}
const char *luna_held(int32_t place) { return held[place]; }
int32_t luna_save_document(const char *name, const char *text) { return name && *name && text && *text; }
void luna_copy(const char *text) { printf("  COPY %s\n", text); }
void luna_share(const char *text) { printf("  SHARE %s\n", text); }
void luna_permissions(void) { printf("  PERMISSIONS\n"); }
void luna_tap(void) {}

int32_t luna_seconds(void) { return test_seconds; }
void luna_pair(int32_t english) { (void)english; printf("  SYNC\n"); }

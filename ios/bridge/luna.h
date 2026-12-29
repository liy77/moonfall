#ifndef MOONFALL_LUNA_H
#define MOONFALL_LUNA_H

/* The phone, for a program that has only numbers and text: host.mika declares the same
 * functions. They are called from the program's thread and return at once. What takes time,
 * asks for permission or goes wrong arrives later as an event of UINativeApp_Next, posted
 * with one of these codes. */
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

enum {
    LUNA_HEARING = 10,  /* the words so far */
    LUNA_HEARD,         /* a whole sentence; listening has ended */
    LUNA_SILENCE,       /* listening has ended without one */
    LUNA_SPOKEN,        /* the voice has finished */
    LUNA_CONTACTS,      /* lines: name, number */
    LUNA_SAVED,         /* "event", "undone", "reminder" or "timer" */
    LUNA_FAILED,        /* what is missing: "microphone", "contacts", "save"... */
    LUNA_EVENTS,        /* lines: time, title, day */
    LUNA_SEARCHING,     /* how far the search of photos is */
    LUNA_PHOTOS,        /* lines: path of a small copy, number */
    LUNA_PHOTO,         /* the path of a large copy */
    LUNA_WAKE,          /* moonfall:// was opened: listen. "here" when someone said "Ei Luna": she already listens */
    LUNA_NOT_OPENED,    /* no app takes the address */
    LUNA_ANSWER,        /* the last turn of the conversation has more words */
    LUNA_ANSWERED,      /* the answer is whole, or "length" when the model had to stop */
    LUNA_ASK_FAILED,    /* the current conversation got no answer: "key", "model", "limit", "busy", "network", "address", "refused", "empty", "long" (it no
                           longer fits) or "server"; luna_problem has the words of the server */
    LUNA_MODELS,        /* lines: id, name */
    LUNA_SIGNED,        /* luna_sign_in has ended: "done", "" when the person closed it, "denied", "late", "network" or "failed" */
    LUNA_STEP,          /* the model uses a tool: "jev", "server · tool", or "" when it goes on */
    LUNA_TOOL_ASKS,     /* luna_tool_asked wants to run: it waits for luna_tool_answer */
    LUNA_TOOLS,         /* lines: name, what it does; or why the server failed, as in LUNA_ASK_FAILED */
    LUNA_COMPACTED,     /* the conversation has a summary now */
    LUNA_PICKED,        /* the number of the option that Jev picked, or "-" and why it did not */
    LUNA_QUOTA,         /* quota lookup finished */
    LUNA_FACE_MOTION    /* "on", "off" (Reduce Motion), or "background" */
};

/* Who speaks in a turn. A note is for the person only: no model reads it. */
enum { LUNA_ROLE_PERSON, LUNA_ROLE_LUNA, LUNA_ROLE_NOTE };
/* How a server is asked. */
enum { LUNA_WIRE_OPENAI, LUNA_WIRE_CLAUDE, LUNA_WIRE_RESPONSES };

const char *luna_locale(void);
const char *luna_translate(const char *source, const char *fallback);
int32_t luna_language(void); /* 0 Portuguese, 1 English */
/* Dates are year * 10000 + month * 100 + day; times are minutes since midnight. */
int32_t luna_date(void);
int32_t luna_minute(void);
const char *luna_asset(const char *name);

void luna_listen(void);
/* Ends the sentence: what was heard so far is delivered. */
void luna_listen_stop(void);
void luna_say(const char *text);
/* Says it after what is being said; SPOKEN comes after the last one. */
void luna_say_more(const char *text);
/* The voices of the chosen language become the lines: id, name. Returns how many. */
int32_t luna_voices(void);
/* Stops both the voice and the listening; neither posts anything. */
void luna_hush(void);

/* Waits for "Ei Luna" whenever nothing else uses the microphone, also with the app in the
 * background or the phone locked. Recognized on the phone; LUNA_FAILED "wake" when it cannot. */
void luna_stay_on(int32_t on);
int32_t luna_in_front(void); /* whether the person sees the app */
/* Luna on the lock screen and in the Dynamic Island: 0 waiting, 1 listening, 2 thinking,
 * 3 speaking, -1 gone. `alert` opens it over the other app, as Siri does. */
void luna_island(int32_t state, const char *text, int32_t alert);

void luna_contacts(const char *name);
void luna_call(const char *number);
void luna_message(const char *number, const char *text, int32_t whatsapp);

/* A negative minute is an event for the whole day. */
void luna_event(const char *title, int32_t date, int32_t minute);
void luna_event_undo(void);
void luna_agenda(int32_t date, int32_t days);
void luna_reminders(void); /* LUNA_EVENTS with the open ones: when, title */
void luna_remind(const char *title, int32_t date, int32_t minute);
void luna_timer(const char *title, int32_t seconds);
void luna_alarm(const char *title, int32_t date, int32_t minute);

/* "dog=dog beach=beach,shore receipt=": words with the names of the image classifier. A
 * photo also counts for a word that is written in it. Month and year are 0 for any. */
void luna_photos(const char *concepts, int32_t month, int32_t year);
void luna_photo_open(int32_t index);
void luna_photo_share(void);
/* The ones that the person marks to send. The number in the order they were marked, or 0. */
int32_t luna_photo_marked(int32_t index);
void luna_photo_mark(int32_t index); /* on or off; -1 clears all */
/* Sends the marked ones, by message to a number or, with "", through the phone's sheet. The person presses send. */
void luna_photos_send(const char *number, const char *text);
void luna_camera(void);

int32_t luna_torch(int32_t on);
int32_t luna_battery(void); /* percent, or -1 */
void luna_brightness(int32_t percent);
/* The text goes at the end of the address, escaped. */
void luna_open(const char *address, const char *text);

/* The lines of the last LUNA_CONTACTS, LUNA_EVENTS or LUNA_PHOTOS. */
int32_t luna_count(void);
const char *luna_line(int32_t index, int32_t part);

/* Settings, by name. "language" (pt, en or "" for the phone's), "voice" (an id of
 * luna_voices) and "speed" (0 to 100) are also read here. */
const char *luna_text(const char *name);
void luna_set_text(const char *name, const char *value);
int32_t luna_number(const char *name, int32_t otherwise);
void luna_set_number(const char *name, int32_t value);
/* Keys stay in the Keychain of this phone. No function gives one back. */
int32_t luna_has_key(const char *provider);
void luna_refresh_quota(const char *provider);
int32_t luna_set_key(const char *provider, const char *key);
/* The ChatGPT plan: its key is the account. "chatgpt.email" tells which one. */
void luna_sign_in(void);
void luna_sign_out(void);
int32_t luna_dark(void); /* the phone's own theme */

/* Conversations, the newest first. One joins them with its first turn, and every change is
 * saved. luna_chat_current is -1 for one that is still empty. */
int32_t luna_chats(void);
const char *luna_chat_title(int32_t index);
int32_t luna_chat_date(int32_t index);
int32_t luna_chat_current(void);
void luna_chat_new(void);
void luna_chat_open(int32_t index);
void luna_chat_rename(int32_t index, const char *title);
void luna_chat_delete(int32_t index);
void luna_chats_delete(void);
/* The turns of the current one: LUNA_ROLE_*. */
int32_t luna_turns(void);
int32_t luna_turn_role(int32_t index);
const char *luna_turn_text(int32_t index);
/* The provider and the model that wrote it, "" when it was not a model. */
const char *luna_turn_provider(int32_t index);
const char *luna_turn_model(int32_t index);
/* The provider of the last answer of a conversation in the list. */
const char *luna_chat_provider(int32_t index);
/* The tools it used, as in LUNA_STEP. */
int32_t luna_turn_steps(int32_t index);
const char *luna_turn_step(int32_t index, int32_t step);
int32_t luna_turn_outside(int32_t index); /* whether it read what a server outside wrote */
/* What the program keeps with the current conversation. */
const char *luna_chat_text(const char *name);
void luna_chat_set_text(const char *name, const char *value);
void luna_turn_add(int32_t role, const char *text);
void luna_turns_cut(int32_t count);

/* Sends the current conversation. The answer becomes its last turn, word by word, even if
 * another conversation is opened: then its end posts LUNA_ANSWER only, as the list has
 * changed. base has no path after /v1; effort may be "", and is left out when the model does
 * not take it. The provider's id chooses its key and what is particular to it. */
void luna_ask(const char *provider, int32_t wire, const char *base, const char *model, const char *effort,
              const char *system);
/* What has arrived stays. Posts nothing. */
void luna_ask_stop(void);
int32_t luna_asking(void); /* 1 for the current conversation, 2 for another one */
/* About how many tokens the next question takes, counted by the server up to the last answer. */
int32_t luna_context_part(int32_t index);
int32_t luna_context_used(void);
/* How many the model takes, when the list of models said so; 0 otherwise. */
int32_t luna_window(const char *provider, const char *model);
/* Puts a summary in place of what came before the last question: LUNA_COMPACTED or
 * LUNA_ASK_FAILED. 0 when there is nothing to summarize. The turns stay for the person;
 * luna_compacted is the first one that the model still reads. */
int32_t luna_compact(const char *provider, int32_t wire, const char *base, const char *model);
int32_t luna_compacted(void);
/* The Auto mode: Jev picks one of the options, each told in a line, for the last question. */
void luna_option(const char *about);
void luna_pick(void);
void luna_pick_stop(void);
/* Tools. The program offers its own before luna_ask, each with a JSON schema; the ones of the
 * servers and Jev join them. For each call LUNA_TOOL_ASKS waits for one of the functions below:
 * nothing runs without the program. */
void luna_tool(const char *name, const char *about, const char *schema);
/* The call that waits: 0 the name of its server, 1 its name, 2 its arguments, 3 the row id of its server, "" for the program's own. */
const char *luna_tool_asked(int32_t part);
const char *luna_tool_arg(const char *name); /* a list has one item a line */
void luna_tool_answer(int32_t yes);          /* 0 refuses; 1 runs one of a server */
void luna_tool_result(const char *text, int32_t failed);
void luna_tool_end(const char *question);    /* the answer ends here, with this */
void luna_tool_page(const char *address);    /* the result is the text of a page */
/* Lists that the person edits. Setting a field one past the last row adds one. The rows of
 * "servers" are MCP servers: name, url and on ("1"). */
int32_t luna_rows(const char *list);
const char *luna_row(const char *list, int32_t index, const char *field);
void luna_row_set(const char *list, int32_t index, const char *field, const char *value);
void luna_row_delete(const char *list, int32_t index);
/* Keeps the token of a server, unless it is "", and tells whether there is one. */
int32_t luna_server_key(int32_t index, const char *token);
void luna_server_check(int32_t index); /* LUNA_TOOLS */
void luna_models(const char *provider, int32_t wire, const char *base);
const char *luna_problem(void);

/* Text that the program keeps while it runs, in LUNA_HOLDS places. "" at first. */
enum { LUNA_HOLDS = 24 };
void luna_hold(int32_t place, const char *text);
const char *luna_held(int32_t place);

int32_t luna_save_document(const char *name, const char *text);
void luna_copy(const char *text);
void luna_share(const char *text);
void luna_permissions(void); /* the page of this app in the phone's settings */
void luna_tap(void);         /* a light touch back */

#ifdef __cplusplus
}
#endif
#endif

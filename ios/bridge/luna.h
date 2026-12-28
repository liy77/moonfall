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
    LUNA_EVENTS,        /* lines: time, title */
    LUNA_SEARCHING,     /* how far the search of photos is */
    LUNA_PHOTOS,        /* lines: path of a small copy, number */
    LUNA_PHOTO,         /* the path of a large copy */
    LUNA_WAKE,          /* moonfall:// was opened: listen */
    LUNA_NOT_OPENED,    /* no app takes the address */
    LUNA_ANSWER,        /* the last turn of the conversation has more words */
    LUNA_ANSWERED,      /* the answer is whole, or "length" when the model had to stop */
    LUNA_ASK_FAILED,    /* the current conversation got no answer: "key", "model", "limit", "busy", "network", "address", "refused", "empty" or
                           "server"; luna_problem has the words of the server */
    LUNA_MODELS,        /* lines: id, name */
    LUNA_SIGNED         /* luna_sign_in has ended: "done", "" when the person closed it, "denied", "late", "network" or "failed" */
};

/* Who speaks in a turn. A note is for the person only: no model reads it. */
enum { LUNA_ROLE_PERSON, LUNA_ROLE_LUNA, LUNA_ROLE_NOTE };
/* How a server is asked. */
enum { LUNA_WIRE_OPENAI, LUNA_WIRE_CLAUDE, LUNA_WIRE_RESPONSES };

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

void luna_contacts(const char *name);
void luna_call(const char *number);
void luna_message(const char *number, const char *text, int32_t whatsapp);

/* A negative minute is an event for the whole day. */
void luna_event(const char *title, int32_t date, int32_t minute);
void luna_event_undo(void);
void luna_agenda(int32_t date);
void luna_remind(const char *title, int32_t date, int32_t minute);
void luna_timer(const char *title, int32_t seconds);
void luna_alarm(const char *title, int32_t date, int32_t minute);

/* "dog=dog beach=beach,shore receipt=": words with the names of the image classifier. A
 * photo also counts for a word that is written in it. Month and year are 0 for any. */
void luna_photos(const char *concepts, int32_t month, int32_t year);
void luna_photo_open(int32_t index);
void luna_photo_share(void);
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
void luna_models(const char *provider, int32_t wire, const char *base);
const char *luna_problem(void);

/* Text that the program keeps while it runs, in LUNA_HOLDS places. "" at first. */
enum { LUNA_HOLDS = 16 };
void luna_hold(int32_t place, const char *text);
const char *luna_held(int32_t place);

void luna_copy(const char *text);
void luna_share(const char *text);
void luna_permissions(void); /* the page of this app in the phone's settings */
void luna_tap(void);         /* a light touch back */

#ifdef __cplusplus
}
#endif
#endif

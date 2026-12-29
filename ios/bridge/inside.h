/* What luna.m and chat.m share. */
#import <UIKit/UIKit.h>
#include "luna.h"

void luna_post(int32_t code, NSString *text);
NSString *luna_string(const char *text);
/* Keeps text until the next call. Only for the program's thread, which copies it at once. */
const char *luna_lend(NSString *text);
/* The lines that luna_count and luna_line tell. */
void luna_keep(NSArray<NSArray<NSString *> *> *lines);
UIViewController *luna_top(void);
/* The Keychain, in chat.m. "" forgets. */
NSString *luna_secret(NSString *name);
BOOL luna_keep_secret(NSString *name, NSString *value);
/* In chatgpt.m: a new access token when the old one has expired. On any thread. */
void luna_chatgpt_refresh(void (^done)(BOOL));
/* In chat.m: reads the conversations. Before the program starts. */
void luna_chats_load(void);
/* What luna_problem tells. */
void luna_set_problem(NSString *text);
NSString *luna_failure_kind(NSInteger status);
NSString *luna_failure_text(id json);
/* The end of the current conversation, for Jev. */
NSDictionary *luna_chat_state(void);
/* https, or http to a computer of the home network. Nil otherwise. */
NSURL *luna_safe_url(NSString *address);

/* Tools of a model: { name, description, schema, label, tool } and "server" or "jev". */
typedef void (^LunaTold)(NSString *text, BOOL failed);
/* In mcp.m: the ones of the servers that are on. On the main queue. */
void luna_tools_gather(NSArray<NSString *> *names, void (^done)(NSArray<NSDictionary *> *tools)); /* names that are taken */
void luna_tool_run(NSDictionary *tool, NSDictionary *arguments, LunaTold done);
void luna_page(NSString *address, LunaTold done);
void luna_search(NSString *terms, LunaTold done);
/* In jev.m. The choice is nil when there is none, and then the kind says why. */
typedef void (^LunaDecided)(NSString *choice, double sure, NSString *kind, NSString *text);
void luna_jev(NSString *question, id state, NSDictionary<NSString *, NSString *> *options, LunaDecided done);
NSDictionary *luna_jev_tool(void);
void luna_jev_run(NSDictionary *arguments, LunaTold done);

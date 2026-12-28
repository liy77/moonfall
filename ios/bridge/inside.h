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

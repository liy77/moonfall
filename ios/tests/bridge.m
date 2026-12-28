/* The real bridge against bridge_server.py, in a simulator without a screen: what the program
 * does in Mikasa is done here by hand. tools/build-ios.sh bridge-test makes it. */
#import <Foundation/Foundation.h>
#include "../bridge/luna.h"

static NSCondition *lock;
static NSMutableArray<NSArray *> *events;

/* Mocida, and the program that luna.m would start. */
void UINativeApp_Post(int code, const char *text) {
    [lock lock];
    [events addObject:@[ @(code), @(text) ]];
    [lock signal];
    [lock unlock];
}
int UINativeApp_Main(int (*run)(void)) { return run(); }
int mikasa_run(void) { return 0; }
void luna_chats_load(void);

static int failures;
static void check(BOOL right, NSString *what) {
    printf("%s %s\n", right ? "ok  " : "FAIL", what.UTF8String);
    if (!right) ++failures;
}

/* The next event of this kind; anything else that failed ends the test. */
static NSString *wait_for(int code) {
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:20];
    for (;;) {
        [lock lock];
        while (!events.count)
            if (![lock waitUntilDate:limit]) {
                [lock unlock];
                printf("FAIL nothing came instead of event %d\n", code);
                exit(1);
            }
        NSArray *event = events.firstObject;
        [events removeObjectAtIndex:0];
        [lock unlock];
        if ([event[0] intValue] == code) return event[1];
        if ([event[0] intValue] == LUNA_ASK_FAILED) {
            printf("FAIL %s: %s\n", [event[1] UTF8String], luna_problem());
            exit(1);
        }
    }
}

static NSString *asked(int part) { return @(luna_tool_asked(part)); }

static void conversation(int wire, const char *name, const char *base) {
    printf("-- %s\n", name);
    luna_chat_new();
    luna_turn_add(LUNA_ROLE_PERSON, "avisa a Ana que estou chegando");
    const char *schema = "{\"type\":\"object\",\"properties\":{\"name\":{\"type\":\"string\"}}}";
    luna_tool("find_contact", "Finds a person", schema);
    luna_tool("send_message", "Sends a message", schema);
    luna_ask("custom", wire, base, "fake", "", "You are Luna.");
    wait_for(LUNA_TOOL_ASKS);
    check([asked(1) isEqualToString:@"find_contact"] && !asked(0).length && !strcmp(luna_tool_arg("name"), "Ana"), @"a tool of the phone asks");
    check(luna_asking() == 1, @"the answer goes on");
    luna_tool_result("Ana Souza | 11 91111-1111", 0);
    wait_for(LUNA_TOOL_ASKS);
    check([asked(0) isEqualToString:@"Fake"] && [asked(1) isEqualToString:@"web_search"] && asked(3).length, @"a tool of the server asks");
    luna_tool_answer(1);
    wait_for(LUNA_TOOL_ASKS);
    check(!strcmp(luna_tool_arg("text"), "chegando já"), @"the second round, with accents");
    luna_tool_answer(0);
    wait_for(LUNA_ANSWERED);
    check(luna_turns() == 2 && !strcmp(luna_turn_text(1), "Vou ver.\n\nNão mandei."), @"the answer is one turn");
    if (failures) printf("     [%s]\n", luna_turn_text(1));
    check(luna_turn_steps(1) == 2 && luna_turn_outside(1) == 1, @"its steps");
    check(luna_asking() == 0, @"and it has ended");
    if (wire != LUNA_WIRE_OPENAI || luna_context_used() > 4000) check(luna_context_used() > 4300 && luna_context_used() < 4400, @"the count of the server");

    check(luna_compact("custom", wire, base, "fake") == 0, @"one question is not compacted");
    luna_turn_add(LUNA_ROLE_PERSON, "e agora?");
    check(luna_compact("custom", wire, base, "fake") == 1, @"two are");
    wait_for(LUNA_COMPACTED);
    check(luna_compacted() == 2 && luna_turns() == 3 && luna_context_used() < 4000, @"the summary took their place");
}

static void talk(void) {
    char base[64], server[64];
    snprintf(base, sizeof base, "http://127.0.0.1:%s/v1", getenv("LUNA_PORT") ?: "8765");
    snprintf(server, sizeof server, "http://127.0.0.1:%s/mcp", getenv("LUNA_PORT") ?: "8765");
    while (luna_rows("servers")) luna_row_delete("servers", 0);
    luna_row_set("servers", 0, "url", server);
    luna_row_set("servers", 0, "name", "Fake");
    luna_server_check(0);
    check(![wait_for(LUNA_TOOLS) length] && luna_count() == 1 && !strcmp(luna_line(0, 0), "web_search"), @"the server tells its tools");
    luna_row_set("servers", 0, "on", "1");
    conversation(LUNA_WIRE_OPENAI, "chat completions", base);
    conversation(LUNA_WIRE_CLAUDE, "messages", base);
    conversation(LUNA_WIRE_RESPONSES, "responses", base);

    printf("-- stopping\n");
    luna_chat_new();
    luna_turn_add(LUNA_ROLE_PERSON, "oi");
    luna_tool("find_contact", "Finds a person", "{\"type\":\"object\"}");
    luna_tool("send_message", "Sends a message", "{\"type\":\"object\"}");
    luna_ask("custom", LUNA_WIRE_CLAUDE, base, "fake", "", "You are Luna.");
    wait_for(LUNA_TOOL_ASKS);
    luna_tool_end("Qual Ana?");
    wait_for(LUNA_ANSWERED);
    check(!strcmp(luna_turn_text(1), "Vou ver.\n\nQual Ana?"), @"a question ends the answer");
    check(!luna_tool_asked(1)[0] && luna_asking() == 0, @"nothing waits any more");
    printf("%d failures\n", failures);
    fflush(stdout);
    exit(failures ? 1 : 0);
}

int main(void) {
    lock = [[NSCondition alloc] init];
    events = [NSMutableArray array];
    setvbuf(stdout, NULL, _IOLBF, 0);
    luna_chats_load();
    [NSThread detachNewThreadWithBlock:^{ @autoreleasepool { talk(); } }];
    dispatch_main();
}

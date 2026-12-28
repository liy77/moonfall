/* Jev, the decision model of TypeSafe: it picks one of the options of a question and says how
 * sure it is. https://docs.typesafe.ai/api/system-one.md */
#import <Foundation/Foundation.h>
#include <stdatomic.h>
#include "inside.h"

void luna_jev(NSString *question, id state, NSDictionary<NSString *, NSString *> *options, LunaDecided done) {
    NSString *key = luna_secret(@"jev");
    if (!key.length || !options.count) {
        done(nil, 0, @"key", @"");
        return;
    }
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:[NSURL URLWithString:@"https://api.typesafe.ai/v1/systemone"]];
    request.HTTPMethod = @"POST";
    request.timeoutInterval = 20;
    [request setValue:[@"Bearer " stringByAppendingString:key] forHTTPHeaderField:@"Authorization"];
    [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
    /* The model of the desktop app. */
    request.HTTPBody = [NSJSONSerialization dataWithJSONObject:@{ @"model": @"jev-1.16.0", @"state": state,
        @"questions": @{ @"pick": @{ @"type": @"choice", @"instructions": question, @"criteria": options } } } options:0 error:nil];
    NSURLSession *session = [NSURLSession sessionWithConfiguration:NSURLSessionConfiguration.ephemeralSessionConfiguration];
    [[session dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
        const NSInteger status = [response isKindOfClass:NSHTTPURLResponse.class] ? ((NSHTTPURLResponse *)response).statusCode : 0;
        NSDictionary *json = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
        if (error || !status) {
            done(nil, 0, @"network", error.localizedDescription ?: @"");
            return;
        }
        if (status != 200) {
            done(nil, 0, luna_failure_kind(status), luna_failure_text(json));
            return;
        }
        NSDictionary *answers = [json isKindOfClass:NSDictionary.class] ? json[@"answers"] : nil;
        NSDictionary *pick = [answers isKindOfClass:NSDictionary.class] ? answers[@"pick"] : nil;
        NSString *choice = [pick isKindOfClass:NSDictionary.class] ? pick[@"choice"] : nil;
        if (![choice isKindOfClass:NSString.class] || !options[choice]) {
            done(nil, 0, @"server", @"");
            return;
        }
        NSNumber *sure = pick[@"confidence"];
        done(choice, [sure isKindOfClass:NSNumber.class] ? sure.doubleValue : 1, nil, nil);
    }] resume];
    [session finishTasksAndInvalidate];
}

/* ---- the Auto mode: which model answers */

static NSMutableDictionary<NSString *, NSString *> *options; /* the program's thread */
static _Atomic(int) picking;

void luna_option(const char *about) {
    @autoreleasepool {
        if (!options) options = [NSMutableDictionary dictionary];
        options[[NSString stringWithFormat:@"m%d", (int)options.count]] = luna_string(about);
    }
}

void luna_pick(void) {
    @autoreleasepool {
        const int turn = ++picking;
        NSDictionary *these = options ?: @{};
        options = nil;
        luna_jev(@"Which model should answer the last message of `request`? Weigh how hard it is, how much a mistake would cost, "
                 @"and speed and price: prefer a small fast model for simple talk, facts, translation and short texts, and a strong "
                 @"one for long reasoning, math, code and careful writing. `before` is the end of the conversation so far.",
                 luna_chat_state(), these, ^(NSString *choice, double sure, NSString *kind, NSString *text) {
            (void)sure;
            if (turn != picking) return;
            if (!choice) luna_set_problem(text);
            luna_post(LUNA_PICKED, choice ? [choice substringFromIndex:1] : [@"-" stringByAppendingString:kind]);
        });
    }
}

void luna_pick_stop(void) { ++picking; }

/* ---- the tool that a model may use in a conversation */

NSDictionary *luna_jev_tool(void) {
    return @{ @"name": @"ask_jev", @"jev": @YES, @"label": @"Jev", @"tool": @"jev",
        @"description": @"Asks Jev, a decision model by TypeSafe, to pick one option. It answers with the option and how sure it is. "
                        @"Use it when the person asks for Jev, or when the answer depends on choosing among clear options and a "
                        @"calibrated second opinion helps. Jev sees only what you send: put every fact that matters in context.",
        @"schema": @{ @"type": @"object", @"required": @[ @"question", @"context", @"options" ], @"properties": @{
            @"question": @{ @"type": @"string", @"description": @"What to decide" },
            @"context": @{ @"type": @"string", @"description": @"The facts it needs" },
            @"options": @{ @"type": @"array", @"description": @"2 to 20 options", @"items": @{ @"type": @"object",
                @"required": @[ @"name", @"meaning" ], @"properties": @{
                    @"name": @{ @"type": @"string" }, @"meaning": @{ @"type": @"string" } } } } } } };
}

void luna_jev_run(NSDictionary *arguments, LunaTold done) {
    NSMutableDictionary *choices = [NSMutableDictionary dictionary];
    id given = arguments[@"options"];
    for (NSDictionary *one in [given isKindOfClass:NSArray.class] ? given : @[]) {
        if ([one isKindOfClass:NSString.class]) choices[(NSString *)one] = (NSString *)one;
        if (![one isKindOfClass:NSDictionary.class] || ![one[@"name"] isKindOfClass:NSString.class]) continue;
        choices[one[@"name"]] = [one[@"meaning"] isKindOfClass:NSString.class] ? one[@"meaning"] : one[@"name"];
    }
    NSString *question = arguments[@"question"], *context = arguments[@"context"];
    if (![question isKindOfClass:NSString.class] || choices.count < 2 || choices.count > 255) {
        done(@"It needs a question and at least two options.", YES);
        return;
    }
    luna_jev(question, @{ @"context": [context isKindOfClass:NSString.class] ? context : @"" }, choices,
             ^(NSString *choice, double sure, NSString *kind, NSString *text) {
        if (choice) done([NSString stringWithFormat:@"Jev picked \"%@\" and is %d%% sure.", choice, (int)(sure * 100 + 0.5)], NO);
        else done([NSString stringWithFormat:@"Jev did not answer (%@): %@", kind, text], YES);
    });
}

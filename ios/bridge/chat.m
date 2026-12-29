/* The conversations, the settings and the models behind luna.h. A conversation is a file in
 * the app's own folder and a key is in the Keychain; only what is asked goes to the model
 * that the person chose, straight from the phone. */
#import <Foundation/Foundation.h>
#import <Security/Security.h>
#include <arpa/inet.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <math.h>
#include "inside.h"

/* ---- settings */

static NSString *setting(NSString *name) { return [@"luna." stringByAppendingString:name]; }

const char *luna_text(const char *name) {
    @autoreleasepool {
        return luna_lend([NSUserDefaults.standardUserDefaults stringForKey:setting(luna_string(name))] ?: @"");
    }
}

void luna_set_text(const char *name, const char *value) {
    @autoreleasepool { [NSUserDefaults.standardUserDefaults setObject:luna_string(value) forKey:setting(luna_string(name))]; }
}

int32_t luna_number(const char *name, int32_t otherwise) {
    @autoreleasepool {
        NSNumber *value = [NSUserDefaults.standardUserDefaults objectForKey:setting(luna_string(name))];
        return [value isKindOfClass:NSNumber.class] ? value.intValue : otherwise;
    }
}

void luna_set_number(const char *name, int32_t value) {
    @autoreleasepool { [NSUserDefaults.standardUserDefaults setInteger:value forKey:setting(luna_string(name))]; }
}

/* ---- keys */

static NSMutableDictionary *key_query(NSString *provider) {
    return [@{ (__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
               (__bridge id)kSecAttrService: @"org.moonfall.luna",
               (__bridge id)kSecAttrAccount: provider } mutableCopy];
}

NSString *luna_secret(NSString *provider) {
    NSMutableDictionary *query = key_query(provider);
    query[(__bridge id)kSecReturnData] = @YES;
    CFTypeRef found = NULL;
    if (SecItemCopyMatching((__bridge CFDictionaryRef)query, &found) != errSecSuccess) return nil;
    NSData *data = CFBridgingRelease(found);
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
}

/* Seconds since 2024, within the nine digits accepted by read_number. */
int32_t luna_seconds(void) { return (int32_t)(NSDate.date.timeIntervalSince1970 - 1704067200); }

int32_t luna_has_key(const char *provider) {
    @autoreleasepool { return luna_secret(luna_string(provider)).length > 0; }
}

/* Show only counters returned by the provider. A cash balance has no denominator.
 * No credential goes to a URL supplied by a model or by an API response. */
static void saveQuota(NSString *provider, NSString *text, int percent) {
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    [prefs setObject:text forKey:setting([@"quota." stringByAppendingString:provider])];
    [prefs setInteger:percent forKey:setting([@"quotaPct." stringByAppendingString:provider])];
}

static void rememberRate(NSString *provider, NSString *model, NSHTTPURLResponse *response) {
    if (!provider.length || ![response isKindOfClass:NSHTTPURLResponse.class]) return;
    if ([@[@"openrouter", @"deepseek", @"ollama", @"lmstudio"] containsObject:provider]) return;
    for (NSArray *names in @[@[@"x-ratelimit-remaining-requests", @"x-ratelimit-limit-requests"],
                             @[@"anthropic-ratelimit-requests-remaining", @"anthropic-ratelimit-requests-limit"]]) {
        NSString *a = [response valueForHTTPHeaderField:names[0]];
        NSString *b = [response valueForHTTPHeaderField:names[1]];
        NSCharacterSet *invalid = NSCharacterSet.decimalDigitCharacterSet.invertedSet;
        if (!a.length || !b.length || [a rangeOfCharacterFromSet:invalid].length || [b rangeOfCharacterFromSet:invalid].length) continue;
        double left = a.doubleValue, total = b.doubleValue;
        if (!(total > 0 && left >= 0 && left <= total && isfinite(total))) continue;
        if (model.length) [NSUserDefaults.standardUserDefaults setObject:model forKey:setting([@"quotaModel." stringByAppendingString:provider])];
        saveQuota(provider, [NSString stringWithFormat:@"%.0f / %.0f · %@", left, total, [NSDateFormatter localizedStringFromDate:NSDate.date dateStyle:NSDateFormatterNoStyle timeStyle:NSDateFormatterShortStyle]], (int)lround(100 * (left / total)));
        return;
    }
}

@interface QuotaSession : NSObject <NSURLSessionTaskDelegate>
@end
@implementation QuotaSession
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completion {
    (void)session; (void)task; (void)response; (void)request;
    completion(nil);
}
@end

void luna_refresh_quota(const char *name) {
    NSString *provider = luna_string(name);
    BOOL router = [provider isEqualToString:@"openrouter"];
    if (!router && ![provider isEqualToString:@"deepseek"]) return;
    NSString *key = luna_secret(provider);
    if (!key.length) return;
    NSString *url = router ? @"https://openrouter.ai/api/v1/key" : @"https://api.deepseek.com/user/balance";
    NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:[NSURL URLWithString:url]];
    [req setValue:[@"Bearer " stringByAppendingString:key] forHTTPHeaderField:@"Authorization"];
    req.timeoutInterval = 10;
    NSURLSessionConfiguration *cfg = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    NSURLSession *session = [NSURLSession sessionWithConfiguration:cfg delegate:[QuotaSession new] delegateQueue:nil];
    BOOL pt = luna_language() == 0;
    saveQuota(provider, @"…", -1);
    [[session dataTaskWithRequest:req completionHandler:^(NSData *data, NSURLResponse *response, NSError *err) {
        if (![luna_secret(provider) isEqualToString:key]) return;
        NSString *line = pt ? @"Sem dados" : @"Unavailable";
        int pct = -1;
        id obj = !err && data && [response isKindOfClass:NSHTTPURLResponse.class] && ((NSHTTPURLResponse *)response).statusCode == 200
            ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
        if ([obj isKindOfClass:NSDictionary.class] && router && [obj[@"data"] isKindOfClass:NSDictionary.class]) {
            id left = obj[@"data"][@"limit_remaining"], total = obj[@"data"][@"limit"];
            if ([total isKindOfClass:NSNumber.class] && [left isKindOfClass:NSNumber.class] &&
                [total doubleValue] > 0 && [left doubleValue] >= 0 && [left doubleValue] <= [total doubleValue]) {
                pct = (int)lround(100 * ([left doubleValue] / [total doubleValue]));
                line = [NSString stringWithFormat:@"$%.2f / $%.2f", [left doubleValue], [total doubleValue]];
            } else if (total == NSNull.null) line = pt ? @"Chave sem teto" : @"No key cap";
        } else if ([obj isKindOfClass:NSDictionary.class] && [obj[@"balance_infos"] isKindOfClass:NSArray.class]) {
            NSMutableArray *amounts = [NSMutableArray array];
            for (id item in obj[@"balance_infos"]) {
                if (![item isKindOfClass:NSDictionary.class]) continue;
                NSString *currency = item[@"currency"], *cash = item[@"total_balance"];
                if (![currency isKindOfClass:NSString.class] || ![@[@"USD",@"CNY"] containsObject:currency] || ![cash isKindOfClass:NSString.class]) continue;
                NSScanner *scanner = [NSScanner scannerWithString:cash];
                double value;
                if ([scanner scanDouble:&value] && scanner.isAtEnd && isfinite(value))
                    [amounts addObject:[NSString stringWithFormat:@"%@ %.2f", currency, value]];
            }
            if (amounts.count) line = [amounts componentsJoinedByString:@" · "];
        }
        saveQuota(provider, line, pct);
        luna_post(LUNA_QUOTA, provider);
    }] resume];
    [session finishTasksAndInvalidate];
}

BOOL luna_keep_secret(NSString *name, NSString *value) {
    saveQuota(name, @"", -1);
    SecItemDelete((__bridge CFDictionaryRef)key_query(name));
    if (!value.length) return YES;
    NSMutableDictionary *item = key_query(name);
    item[(__bridge id)kSecValueData] = [value dataUsingEncoding:NSUTF8StringEncoding];
    item[(__bridge id)kSecAttrAccessible] = (__bridge id)kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly;
    return SecItemAdd((__bridge CFDictionaryRef)item, NULL) == errSecSuccess;
}

int32_t luna_set_key(const char *provider, const char *key) {
    @autoreleasepool {
        /* A key that was pasted often brings a space or a line. */
        return luna_keep_secret(luna_string(provider), [luna_string(key)
            stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet]);
    }
}

/* ---- conversations: { id, title, changed, turns: [{ role, text }] } */

typedef NSMutableDictionary<NSString *, id> Chat;

static NSObject *guard;                /* for everything below */
static NSMutableArray<Chat *> *chats;  /* the ones with a turn, the newest first */
static Chat *current;

static NSURL *chat_folder(void) {
    NSURL *url = [[NSFileManager.defaultManager URLsForDirectory:NSApplicationSupportDirectory
                                                       inDomains:NSUserDomainMask].firstObject
        URLByAppendingPathComponent:@"MoonFall/chats" isDirectory:YES];
    [NSFileManager.defaultManager createDirectoryAtURL:url withIntermediateDirectories:YES attributes:nil error:nil];
    return url;
}

static NSURL *chat_file(Chat *chat) {
    return [chat_folder() URLByAppendingPathComponent:[chat[@"id"] stringByAppendingPathExtension:@"json"]];
}

static Chat *new_chat(void) {
    return [@{ @"id": NSUUID.UUID.UUIDString, @"title": @"", @"changed": @(NSDate.date.timeIntervalSince1970),
               @"turns": [NSMutableArray array] } mutableCopy];
}

static dispatch_queue_t disk(void) {
    static dispatch_queue_t queue;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ queue = dispatch_queue_create("org.moonfall.chats", DISPATCH_QUEUE_SERIAL); });
    return queue;
}

/* Guard held. */
static void save(Chat *chat) {
    if (![chats containsObject:chat]) return;
    NSData *data = [NSJSONSerialization dataWithJSONObject:chat options:0 error:nil];
    NSURL *file = chat_file(chat);
    dispatch_async(disk(), ^{
        [data writeToURL:file options:NSDataWritingAtomic | NSDataWritingFileProtectionCompleteUntilFirstUserAuthentication
                   error:nil];
    });
}

/* Guard held. A conversation joins the list with its first turn. */
static void touched(Chat *chat) {
    chat[@"changed"] = @(NSDate.date.timeIntervalSince1970);
    [chats removeObjectIdenticalTo:chat];
    [chats insertObject:chat atIndex:0];
    save(chat);
}

static void peer_schedule(void);
void luna_chats_load(void) {
    guard = [[NSObject alloc] init];
    chats = [NSMutableArray array];
    for (NSURL *file in [NSFileManager.defaultManager contentsOfDirectoryAtURL:chat_folder()
                             includingPropertiesForKeys:nil options:0 error:nil]) {
        NSData *data = [NSData dataWithContentsOfURL:file];
        Chat *chat = data ? [NSJSONSerialization JSONObjectWithData:data options:NSJSONReadingMutableContainers error:nil] : nil;
        if (![chat isKindOfClass:NSMutableDictionary.class] || ![chat[@"id"] isKindOfClass:NSString.class] ||
            ![chat[@"title"] isKindOfClass:NSString.class] || ![chat[@"changed"] isKindOfClass:NSNumber.class] ||
            ![chat[@"turns"] isKindOfClass:NSMutableArray.class]) continue;
        BOOL whole = YES;
        for (NSDictionary *turn in chat[@"turns"])
            whole = whole && [turn isKindOfClass:NSDictionary.class] && [turn[@"role"] isKindOfClass:NSNumber.class] &&
                [turn[@"text"] isKindOfClass:NSString.class];
        if (whole) [chats addObject:chat];
    }
    [chats sortUsingComparator:^NSComparisonResult(Chat *a, Chat *b) { return [b[@"changed"] compare:a[@"changed"]]; }];
    current = new_chat();
    static dispatch_once_t once;
    dispatch_once(&once, ^{ peer_schedule(); });
}

/* Guard held. */
static Chat *chat_at(int32_t index) {
    return index >= 0 && index < (int32_t)chats.count ? chats[index] : nil;
}

int32_t luna_chats(void) {
    @synchronized(guard) { return (int32_t)chats.count; }
}

const char *luna_chat_title(int32_t index) {
    @autoreleasepool {
        @synchronized(guard) { return luna_lend(chat_at(index)[@"title"] ?: @""); }
    }
}

int32_t luna_chat_date(int32_t index) {
    @autoreleasepool {
        double changed;
        @synchronized(guard) { changed = [chat_at(index)[@"changed"] doubleValue]; }
        NSDateComponents *day = [[NSCalendar calendarWithIdentifier:NSCalendarIdentifierGregorian]
            components:NSCalendarUnitYear | NSCalendarUnitMonth | NSCalendarUnitDay
              fromDate:[NSDate dateWithTimeIntervalSince1970:changed]];
        return (int32_t)(day.year * 10000 + day.month * 100 + day.day);
    }
}

int32_t luna_chat_current(void) {
    @synchronized(guard) {
        const NSUInteger index = [chats indexOfObjectIdenticalTo:current];
        return index == NSNotFound ? -1 : (int32_t)index;
    }
}

void luna_chat_new(void) {
    @autoreleasepool {
        @synchronized(guard) { current = new_chat(); }
    }
}

void luna_chat_open(int32_t index) {
    @synchronized(guard) { current = chat_at(index) ?: current; }
}

void luna_chat_rename(int32_t index, const char *title) {
    @autoreleasepool {
        @synchronized(guard) {
            Chat *chat = chat_at(index);
            if (!chat) return;
            chat[@"title"] = luna_string(title);
            save(chat);
        }
    }
}

/* Guard held. */
static void forget(Chat *chat) {
    NSURL *file = chat_file(chat);
    [chats removeObjectIdenticalTo:chat];
    if (chat == current) current = new_chat();
    dispatch_async(disk(), ^{ [NSFileManager.defaultManager removeItemAtURL:file error:nil]; });
}

void luna_chat_delete(int32_t index) {
    @autoreleasepool {
        @synchronized(guard) {
            Chat *chat = chat_at(index);
            if (chat) forget(chat);
        }
    }
}

void luna_chats_delete(void) {
    @autoreleasepool {
        @synchronized(guard) {
            for (Chat *chat in [chats copy]) forget(chat);
        }
    }
}

int32_t luna_turns(void) {
    @synchronized(guard) { return (int32_t)[current[@"turns"] count]; }
}

static NSDictionary *turn_at(int32_t index) {
    NSArray *turns = current[@"turns"];
    return index >= 0 && index < (int32_t)turns.count ? turns[index] : nil;
}

int32_t luna_turn_role(int32_t index) {
    @synchronized(guard) { return [turn_at(index)[@"role"] intValue]; }
}

const char *luna_turn_text(int32_t index) {
    @autoreleasepool {
        @synchronized(guard) { return luna_lend(turn_at(index)[@"text"] ?: @""); }
    }
}

/* Guard held. A file may hold anything. */
static NSString *part_of(NSDictionary *turn, NSString *name) {
    return [turn[name] isKindOfClass:NSString.class] ? turn[name] : @"";
}

const char *luna_turn_provider(int32_t index) {
    @autoreleasepool {
        @synchronized(guard) { return luna_lend(part_of(turn_at(index), @"provider")); }
    }
}

const char *luna_turn_model(int32_t index) {
    @autoreleasepool {
        @synchronized(guard) { return luna_lend(part_of(turn_at(index), @"model")); }
    }
}

const char *luna_chat_provider(int32_t index) {
    @autoreleasepool {
        @synchronized(guard) {
            for (NSDictionary *turn in [chat_at(index)[@"turns"] reverseObjectEnumerator])
                if (part_of(turn, @"provider").length) return luna_lend(part_of(turn, @"provider"));
            return luna_lend(@"");
        }
    }
}

int32_t luna_turn_steps(int32_t index) {
    @synchronized(guard) {
        NSArray *steps = turn_at(index)[@"steps"];
        return [steps isKindOfClass:NSArray.class] ? (int32_t)steps.count : 0;
    }
}

const char *luna_turn_step(int32_t index, int32_t step) {
    @autoreleasepool {
        @synchronized(guard) {
            NSArray *steps = turn_at(index)[@"steps"];
            const BOOL there = [steps isKindOfClass:NSArray.class] && step >= 0 && step < (int32_t)steps.count;
            return luna_lend(there && [steps[step] isKindOfClass:NSString.class] ? steps[step] : @"");
        }
    }
}

int32_t luna_turn_outside(int32_t index) {
    @synchronized(guard) { return turn_at(index)[@"outside"] != nil; }
}

const char *luna_chat_text(const char *name) {
    @autoreleasepool {
        @synchronized(guard) { return luna_lend(part_of(current, [@"own." stringByAppendingString:luna_string(name)])); }
    }
}

void luna_chat_set_text(const char *name, const char *value) {
    @autoreleasepool {
        @synchronized(guard) {
            current[[@"own." stringByAppendingString:luna_string(name)]] = luna_string(value);
            /* One without turns is not kept yet. */
            if ([chats indexOfObjectIdenticalTo:current] != NSNotFound) save(current);
        }
    }
}

void luna_turn_add(int32_t role, const char *text) {
    @autoreleasepool {
        @synchronized(guard) {
            [current[@"turns"] addObject:[@{ @"role": @(role), @"text": luna_string(text) } mutableCopy]];
            touched(current);
        }
    }
}

void luna_turns_cut(int32_t count) {
    @autoreleasepool {
        @synchronized(guard) {
            NSMutableArray *turns = current[@"turns"];
            if (count < 0 || count >= (int32_t)turns.count) return;
            [turns removeObjectsInRange:NSMakeRange(count, turns.count - count)];
            /* The summary tells what is no longer there. */
            if ([current[@"from"] isKindOfClass:NSNumber.class] && [current[@"from"] integerValue] > count)
                [current removeObjectsForKeys:@[ @"summary", @"from" ]];
            if ([current[@"counted"] isKindOfClass:NSNumber.class] && [current[@"counted"] integerValue] > count)
                [current removeObjectsForKeys:@[ @"used", @"counted" ]];
            touched(current);
        }
    }
}

/* ---- the models */

static NSString *problem; /* guard */

const char *luna_problem(void) {
    @autoreleasepool {
        @synchronized(guard) { return luna_lend(problem ?: @""); }
    }
}

static BOOL is_claude(int32_t wire) { return wire == LUNA_WIRE_CLAUDE; }

/* A computer of the home network, where plain http is usual. */
static BOOL is_near(NSString *host) {
    struct in_addr address;
    if (inet_pton(AF_INET, host.UTF8String, &address) == 1) {
        const uint32_t ip = ntohl(address.s_addr);
        return ip >> 24 == 127 || ip >> 24 == 10 || ip >> 20 == 0xac1 || ip >> 16 == 0xc0a8;
    }
    return [host isEqualToString:@"localhost"] || [host hasSuffix:@".local"];
}

/* The address as a person types it. Nil when it is wrong or a key sent there could be read on
 * the way. */
static NSURL *url_of(NSString *base, NSString *path) {
    base = [base stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
    for (NSString *end in @[ @"/", @"/chat/completions", @"/" ])
        while ([base hasSuffix:end]) base = [base substringToIndex:base.length - end.length];
    if (![base containsString:@"://"])
        base = [(is_near([NSURL URLWithString:[@"http://" stringByAppendingString:base]].host) ? @"http://" : @"https://")
            stringByAppendingString:base];
    NSURL *url = [NSURL URLWithString:[base stringByAppendingString:path]];
    if (!url.host.length || url.user) return nil;
    NSString *scheme = url.scheme.lowercaseString;
    return [scheme isEqualToString:@"https"] || ([scheme isEqualToString:@"http"] && is_near(url.host)) ? url : nil;
}

NSURL *luna_safe_url(NSString *address) {
    address = [address stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
    if (![address containsString:@"://"]) address = [@"https://" stringByAppendingString:address];
    NSURL *url = [NSURL URLWithString:address];
    if (!url.host.length || url.user) return nil;
    NSString *scheme = url.scheme.lowercaseString;
    return [scheme isEqualToString:@"https"] || ([scheme isEqualToString:@"http"] && is_near(url.host)) ? url : nil;
}

static NSMutableURLRequest *request_to(NSString *provider, NSString *base, NSString *path, int32_t wire) {
    NSString *key = luna_secret(provider);
    /* An OpenRouter key goes to OpenRouter. */
    if ([provider isEqualToString:@"openai"] && [key hasPrefix:@"sk-or-"]) base = @"https://openrouter.ai/api/v1";
    NSURL *url = url_of(base, path);
    if (!url) return nil;
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url];
    if (is_claude(wire)) {
        [request setValue:@"2026-10-21" forHTTPHeaderField:@"anthropic-version"];
        if (key.length) [request setValue:key forHTTPHeaderField:@"x-api-key"];
    } else if (key.length) {
        [request setValue:[@"Bearer " stringByAppendingString:key] forHTTPHeaderField:@"Authorization"];
    }
    return request;
}

/* The Claude models whose requests may be declined and that the API can hand to another one. */
static BOOL has_fallback(NSString *model) {
    for (NSString *start in @[ @"claude-opus-5", @"claude-fable-5", @"claude-sonnet-5-5", @"claude-sonnet-5-6" ])
        if ([model hasPrefix:start]) return YES;
    return NO;
}

/* ---- how much of a model's memory a conversation takes. Guard held. */

/* About three and a half bytes a token, in the languages that people use here. */
static NSInteger tokens_in(NSString *text) {
    return (NSInteger)([text lengthOfBytesUsingEncoding:NSUTF8StringEncoding] * 10 / 35);
}

enum { INSTRUCTIONS = 3500, MOST_ROUNDS = 60 }; /* the tokens of Luna's own and her tools; as on the desktop */

/* The turns before this one went into the summary. */
static NSUInteger first_sent(Chat *chat) {
    NSNumber *from = chat[@"from"];
    const NSInteger at = [from isKindOfClass:NSNumber.class] && part_of(chat, @"summary").length ? from.integerValue : 0;
    return at > 0 && at <= (NSInteger)[chat[@"turns"] count] ? (NSUInteger)at : 0;
}

static NSInteger payload_tokens(NSArray *items) {
    if (!items.count) return 0;
    NSData *data = [NSJSONSerialization dataWithJSONObject:items options:0 error:nil];
    return (data.length * 10 + 34) / 35;
}

static NSInteger section_tokens(NSString *system, NSString *tag) {
    NSRange start = [system rangeOfString:[NSString stringWithFormat:@"<%@>",tag]];
    NSRange end = [system rangeOfString:[NSString stringWithFormat:@"</%@>",tag]];
    if (start.location == NSNotFound || end.location == NSNotFound || start.location >= end.location) return 0;
    return tokens_in([system substringWithRange:NSMakeRange(start.location, NSMaxRange(end) - start.location)]);
}

int32_t luna_context_part(int32_t index) {
    @synchronized(guard) {
        NSArray *parts = current[@"profile"];
        if (![parts isKindOfClass:NSArray.class] || index < 0 || index >= (int32_t)parts.count || ![parts[index] isKindOfClass:NSNumber.class]) return 0;
        return (int32_t)MIN(10000000,MAX(0,[parts[index] integerValue]));
    }
}

static void forget_count(Chat *chat) { [chat removeObjectsForKeys:@[ @"used", @"counted" ]]; }

int32_t luna_context_used(void) {
    @autoreleasepool {
        @synchronized(guard) {
            NSArray *turns = current[@"turns"];
            if (!turns.count) return 0;
            NSNumber *used = current[@"used"], *counted = current[@"counted"];
            NSUInteger at = first_sent(current);
            NSInteger total = INSTRUCTIONS + tokens_in(part_of(current, @"summary"));
            /* The server counted everything up to here. */
            if ([used isKindOfClass:NSNumber.class] && [counted isKindOfClass:NSNumber.class] &&
                counted.unsignedIntegerValue <= turns.count && counted.unsignedIntegerValue >= at) {
                total = used.integerValue;
                at = counted.unsignedIntegerValue;
            }
            for (; at < turns.count; ++at)
                if ([turns[at][@"role"] intValue] != LUNA_ROLE_NOTE) total += tokens_in(turns[at][@"text"]) + 4;
            return (int32_t)MIN(total, INT32_MAX);
        }
    }
}

int32_t luna_compacted(void) {
    @synchronized(guard) { return (int32_t)first_sent(current); }
}

/* What the list of models of a provider said, by "provider/model". */
int32_t luna_window(const char *provider, const char *model) {
    @autoreleasepool {
        NSDictionary *all = [NSUserDefaults.standardUserDefaults dictionaryForKey:@"luna.windows"];
        return [all[[NSString stringWithFormat:@"%@/%@", luna_string(provider), luna_string(model)]] intValue];
    }
}

static void keep_windows(NSString *provider, NSArray *models) {
    NSMutableDictionary *all = [[NSUserDefaults.standardUserDefaults dictionaryForKey:@"luna.windows"] mutableCopy]
        ?: [NSMutableDictionary dictionary];
    for (NSDictionary *model in models) {
        if (![model isKindOfClass:NSDictionary.class] || ![model[@"id"] isKindOfClass:NSString.class]) continue;
        NSString *name = [model[@"id"] hasPrefix:@"models/"] ? [model[@"id"] substringFromIndex:7] : model[@"id"];
        for (NSString *field in @[ @"max_input_tokens", @"context_length", @"context_window", @"max_context_length" ])
            if ([model[field] isKindOfClass:NSNumber.class] && [model[field] intValue] > 0) {
                all[[NSString stringWithFormat:@"%@/%@", provider, name]] = @([model[field] intValue]);
                break;
            }
    }
    [NSUserDefaults.standardUserDefaults setObject:all forKey:@"luna.windows"];
}

/* The person and Luna, taking turns from the person on, up to a turn. Guard held. */
static NSArray *messages(Chat *chat, NSUInteger end) {
    NSMutableArray<NSMutableDictionary *> *out = [NSMutableArray array];
    NSArray *turns = chat[@"turns"];
    for (NSUInteger i = first_sent(chat); i < end; ++i) {
        const int role = [turns[i][@"role"] intValue];
        NSString *text = turns[i][@"text"];
        if (role > LUNA_ROLE_LUNA || !text.length || (!out.count && role != LUNA_ROLE_PERSON)) continue;
        NSString *name = role == LUNA_ROLE_PERSON ? @"user" : @"assistant";
        if ([out.lastObject[@"role"] isEqualToString:name])
            out.lastObject[@"content"] = [NSString stringWithFormat:@"%@\n\n%@", out.lastObject[@"content"], text];
        else
            [out addObject:[@{ @"role": name, @"content": text } mutableCopy]];
    }
    return out;
}

/* What Jev knows when it picks a model: the last question and a little of what came before. */
NSDictionary *luna_chat_state(void) {
    @synchronized(guard) {
        NSArray<NSDictionary *> *all = messages(current, [current[@"turns"] count]);
        NSMutableString *before = [NSMutableString string];
        for (NSUInteger i = all.count > 5 ? all.count - 5 : 0; i + 1 < all.count; ++i) {
            NSString *text = all[i][@"content"];
            [before appendFormat:@"%@: %@\n", all[i][@"role"], text.length > 1200 ? [text substringToIndex:1200] : text];
        }
        NSString *last = all.lastObject[@"content"] ?: @"";
        return @{ @"request": last.length > 12000 ? [last substringToIndex:12000] : last, @"before": before };
    }
}

NSString *luna_failure_kind(NSInteger status) {
    if (status == 401 || status == 403) return @"key";
    if (status == 404) return @"model";
    if (status == 402 || status == 429) return @"limit";
    if (status == 503 || status == 529) return @"busy";
    return @"server";
}

/* {"error":{"message":"..."}}, {"error":"..."} or [{"error":...}] */
NSString *luna_failure_text(id json) {
    if ([json isKindOfClass:NSArray.class]) json = [json firstObject];
    if (![json isKindOfClass:NSDictionary.class]) return @"";
    id error = json[@"error"];
    if ([error isKindOfClass:NSDictionary.class]) error = error[@"message"];
    if (![error isKindOfClass:NSString.class]) error = json[@"message"] ?: json[@"detail"];
    return [error isKindOfClass:NSString.class] ? error : @"";
}

/* What a provider needs besides the format it shares with others, as in host/services.mika. */
static void tune(NSMutableDictionary *body, NSMutableURLRequest *request, NSString *provider, NSString *effort) {
    if ([provider isEqualToString:@"openrouter"]) {
        [request setValue:@"MoonFall" forHTTPHeaderField:@"X-Title"];
        body[@"reasoning"] = effort.length ? @{ @"effort": effort } : @{ @"enabled": @NO };
        body[@"provider"] = @{ @"sort": @"latency" };
    } else if ([provider isEqualToString:@"deepseek"]) {
        body[@"thinking"] = @{ @"type": effort.length ? @"enabled" : @"disabled" };
    } else if (effort.length) {
        body[@"reasoning_effort"] = effort;
    }
    /* A server of someone's own may refuse a field that it does not know. */
    if (![provider isEqualToString:@"custom"]) body[@"stream_options"] = @{ @"include_usage": @YES };
}

/* The tools in the words of each format. */
static NSArray *tools_for(int32_t wire, NSArray<NSDictionary *> *tools) {
    NSMutableArray *out = [NSMutableArray array];
    for (NSDictionary *tool in tools) {
        NSString *name = tool[@"name"], *about = tool[@"description"];
        if (is_claude(wire)) {
            [out addObject:@{ @"name": name, @"description": about, @"input_schema": tool[@"schema"] }];
        } else if (wire == LUNA_WIRE_RESPONSES) {
            [out addObject:@{ @"type": @"function", @"name": name, @"description": about, @"parameters": tool[@"schema"], @"strict": @NO }];
        } else {
            [out addObject:@{ @"type": @"function", @"function": @{ @"name": name, @"description": about, @"parameters": tool[@"schema"] } }];
        }
    }
    return out;
}

/* Nil for an address that is not right. `steps` is what the model did with its tools since the
 * last turn, in the words of the format. */
static NSURLRequest *question(NSString *provider, int32_t wire, NSString *base, NSString *model, NSString *effort,
                              NSString *system, NSArray<NSDictionary *> *turns, NSArray *steps, NSArray *tools) {
    NSMutableURLRequest *request = request_to(provider, base, is_claude(wire) ? @"/messages"
        : wire == LUNA_WIRE_RESPONSES ? @"/responses" : @"/chat/completions", wire);
    if (!request) return nil;
    NSMutableDictionary *body = [@{ @"model": model, @"stream": @YES } mutableCopy];
    if (tools.count) body[@"tools"] = tools_for(wire, tools);
    if (is_claude(wire)) {
        body[@"max_tokens"] = @32000;
        body[@"system"] = system;
        body[@"messages"] = [turns arrayByAddingObjectsFromArray:steps];
        body[@"cache_control"] = @{ @"type": @"ephemeral" };
        if (effort.length) body[@"output_config"] = @{ @"effort": effort };
        /* The quickest answer, unless the person chose an effort. */
        else if ([model hasPrefix:@"claude-haiku-5"]) body[@"thinking"] = @{ @"type": @"disabled" };
        if (has_fallback(model)) {
            body[@"fallbacks"] = @"default";
            [request setValue:@"server-side-fallback-2026-07-01" forHTTPHeaderField:@"anthropic-beta"];
        }
    } else if (wire == LUNA_WIRE_RESPONSES) {
        NSMutableArray *input = [NSMutableArray array];
        for (NSDictionary *turn in turns)
            [input addObject:@{ @"role": turn[@"role"], @"content": @[ @{
                @"type": [turn[@"role"] isEqualToString:@"user"] ? @"input_text" : @"output_text", @"text": turn[@"content"] } ] }];
        body[@"instructions"] = system;
        body[@"input"] = [input arrayByAddingObjectsFromArray:steps];
        body[@"store"] = @NO;
        if (tools.count) body[@"include"] = @[ @"reasoning.encrypted_content" ];
        if (effort.length) body[@"reasoning"] = @{ @"effort": effort };
    } else {
        body[@"messages"] = [[@[ @{ @"role": @"system", @"content": system } ] arrayByAddingObjectsFromArray:turns]
            arrayByAddingObjectsFromArray:steps];
        tune(body, request, provider, effort);
    }
    request.HTTPBody = [NSJSONSerialization dataWithJSONObject:body options:0 error:nil];
    request.HTTPMethod = @"POST";
    [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
    [request setValue:@"text/event-stream" forHTTPHeaderField:@"Accept"];
    return request;
}

void luna_set_problem(NSString *text) {
    if (!text) text = @"";
    @synchronized(guard) { problem = text.length > 400 ? [text substringToIndex:400] : text; }
}

static void fail(NSString *kind, NSString *text) {
    luna_set_problem(text);
    /* The conversation no longer fits in the model: compacting it helps. */
    NSString *said = text.lowercaseString;
    for (NSString *sign in @[ @"context length", @"context_length", @"context window", @"maximum context", @"prompt is too long", @"too many tokens" ])
        if ([said containsString:sign]) kind = @"long";
    luna_post(LUNA_ASK_FAILED, kind);
}

@interface Answer : NSObject <NSURLSessionDataDelegate>
@property(nonatomic, strong) Chat *chat;
@property(nonatomic, copy) NSString *provider, *model;
@property(nonatomic) int32_t wire;
@property(nonatomic, strong) NSURLSession *session;
/* The same question with another effort, more steps or other tools. */
@property(nonatomic, copy) NSURLRequest *(^ask)(NSString *effort, NSArray *steps, NSArray *tools);
@property(nonatomic, strong) NSMutableArray<NSString *> *efforts; /* the ones still to try */
/* The turn before which everything becomes the summary; 0 for an answer to the person. */
@property(nonatomic) NSUInteger compacting;
@property(nonatomic, strong) NSArray<NSDictionary *> *phone; /* the tools of the program */
/* The call that the program decides about, and meanwhile what it was asked with. */
@property(nonatomic, strong) NSDictionary *wanted, *given;
@property(nonatomic, copy) NSString *arguments;
@end

static Answer *answering; /* guard */

@implementation Answer {
    NSMutableData *_line, *_body;
    NSMutableDictionary *_turn;
    NSMutableString *_summary;
    NSInteger _status;
    NSString *_stop, *_failure;
    BOOL _told, _refreshed;
    UIBackgroundTaskIdentifier _task;
    /* Tools. Each entry of _calls has "id", "name" and "arguments". */
    NSArray<NSDictionary *> *_tools;
    NSMutableArray *_steps, *_calls, *_results;
    NSMutableArray<NSMutableDictionary *> *_blocks; /* Claude: the message; Responses: its items */
    NSMutableDictionary *_message;                  /* chat completions: the message */
    NSInteger _first, _rounds;                      /* the tokens of the first request */
    NSUInteger _begun;                              /* where the text of this round starts */
}

- (void)start {
    /* Leaving the app does not cut the answer. */
    _task = [UIApplication.sharedApplication beginBackgroundTaskWithName:@"answer" expirationHandler:^{ [self stop]; }];
    _steps = [NSMutableArray array];
    if (self.compacting) {
        _summary = [NSMutableString string];
        [self send];
        return;
    }
    luna_tools_gather([self.phone valueForKey:@"name"], ^(NSArray<NSDictionary *> *tools) {
        if (![self running]) return;
        self->_tools = [self.phone arrayByAddingObjectsFromArray:tools];
        if (luna_secret(@"jev").length) self->_tools = [self->_tools arrayByAddingObject:luna_jev_tool()];
        [self send];
    });
}

- (void)send {
    NSURLRequest *request = self.ask(self.efforts.firstObject, _steps, _tools);
    _status = 0;
    _line = [NSMutableData data];
    _body = [NSMutableData data];
    _calls = [NSMutableArray array];
    _blocks = [NSMutableArray array];
    _message = [NSMutableDictionary dictionary];
    _stop = nil;
    @synchronized(guard) { _begun = [_turn[@"text"] length]; }
    NSURLSessionConfiguration *how = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    how.timeoutIntervalForRequest = 180; /* a model may think for a while before the first word */
    how.waitsForConnectivity = NO;
    self.session = [NSURLSession sessionWithConfiguration:how delegate:self delegateQueue:nil];
    [[self.session dataTaskWithRequest:request] resume];
}

/* Whether a refusal has another try: without tools or an effort that the model does not take, or
 * with a new token for the ChatGPT account. */
- (BOOL)again {
    if (![self running]) return NO;
    if (self.wire == LUNA_WIRE_RESPONSES && _status == 401 && !_refreshed) {
        _refreshed = YES;
        luna_chatgpt_refresh(^(BOOL renewed) {
            if (renewed && [self running]) [self send];
            else [self over:nil];
        });
        return YES;
    }
    if (_turn || _steps.count || (_status != 400 && _status != 404 && _status != 422)) return NO;
    NSString *said = [[NSString alloc] initWithData:_body encoding:NSUTF8StringEncoding].lowercaseString ?: @"";
    if (_tools.count && ([said containsString:@"tool"] || [said containsString:@"function"])) {
        _tools = @[];
        [self send];
        return YES;
    }
    if (_status == 404 || self.efforts.count < 2) return NO;
    if (self.wire != LUNA_WIRE_RESPONSES && ![said containsString:@"effort"] && ![said containsString:@"reasoning"] &&
        ![said containsString:@"thinking"]) return NO;
    [self.efforts removeObjectAtIndex:0];
    [self send];
    return YES;
}

- (void)rest {
    const UIBackgroundTaskIdentifier task = _task;
    _task = UIBackgroundTaskInvalid;
    if (task != UIBackgroundTaskInvalid)
        dispatch_async(dispatch_get_main_queue(), ^{ [UIApplication.sharedApplication endBackgroundTask:task]; });
}

- (BOOL)running {
    @synchronized(guard) { return answering == self; }
}

- (void)stop {
    @synchronized(guard) {
        if (answering != self) return;
        answering = nil;
        self.wanted = nil;
        if (_turn) touched(self.chat);
    }
    [self.session invalidateAndCancel];
    [self rest];
}

/* The key goes to the address that the person chose and nowhere else. */
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
             completionHandler:(void (^)(NSURLRequest *))completion {
    (void)session, (void)task, (void)response, (void)request;
    completion(nil);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveResponse:(NSURLResponse *)response
     completionHandler:(void (^)(NSURLSessionResponseDisposition))completion {
    (void)session, (void)task;
    _status = [response isKindOfClass:NSHTTPURLResponse.class] ? ((NSHTTPURLResponse *)response).statusCode : 0;
    if (_status == 200 || _status == 429) rememberRate(self.provider, self.model, (NSHTTPURLResponse *)response);
    completion(NSURLSessionResponseAllow);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    (void)session, (void)task;
    if (_status != 200) {
        if (_body.length < 65536) [_body appendData:data];
        return;
    }
    [data enumerateByteRangesUsingBlock:^(const void *bytes, NSRange range, BOOL *stop) {
        (void)stop;
        const char *at = bytes, *end = at + range.length;
        while (at < end) {
            const char *line = memchr(at, '\n', (size_t)(end - at));
            [self->_line appendBytes:at length:(NSUInteger)((line ?: end) - at)];
            if (!line) break;
            [self event:self->_line];
            self->_line.length = 0;
            at = line + 1;
        }
    }];
}

static NSDictionary *dictionary(id value) { return [value isKindOfClass:NSDictionary.class] ? value : nil; }
static NSString *text_in(id value) { return [value isKindOfClass:NSString.class] ? value : @""; }

/* The tokens that went in, added over the names that each format uses. */
- (void)count:(NSDictionary *)usage {
    if (_first || !usage) return;
    NSInteger all = 0;
    for (NSString *name in @[ @"input_tokens", @"cache_creation_input_tokens", @"cache_read_input_tokens", @"prompt_tokens" ]) {
        if (self.wire == LUNA_WIRE_RESPONSES && [name hasPrefix:@"cache"]) continue;
        if ([usage[name] isKindOfClass:NSNumber.class]) all += [usage[name] integerValue];
    }
    _first = all;
}

- (void)event:(NSData *)line {
    if (line.length < 7 || memcmp(line.bytes, "data:", 5)) return;
    NSDictionary *json = [NSJSONSerialization JSONObjectWithData:[line subdataWithRange:NSMakeRange(5, line.length - 5)]
                                                         options:0 error:nil];
    if (![json isKindOfClass:NSDictionary.class]) return; /* [DONE] */
    if (json[@"error"] && json[@"error"] != NSNull.null) {
        _failure = luna_failure_text(json);
        return;
    }
    id text = nil, stop = nil;
    if (is_claude(self.wire)) {
        NSDictionary *delta = dictionary(json[@"delta"]);
        NSString *type = text_in(json[@"type"]), *kind = text_in(delta[@"type"]);
        if ([type isEqualToString:@"message_start"]) [self count:dictionary(dictionary(json[@"message"])[@"usage"])];
        if ([type isEqualToString:@"content_block_start"] && dictionary(json[@"content_block"]))
            [_blocks addObject:[json[@"content_block"] mutableCopy]];
        if ([type isEqualToString:@"content_block_delta"]) {
            /* What the block is made of; it goes back to the model as it came. */
            NSString *field = @{ @"text_delta": @"text", @"thinking_delta": @"thinking", @"signature_delta": @"signature",
                                 @"input_json_delta": @"partial_json" }[kind];
            NSMutableDictionary *block = _blocks.lastObject;
            if (field) block[field] = [text_in(block[field]) stringByAppendingString:text_in(delta[field])];
            if ([kind isEqualToString:@"text_delta"]) text = delta[@"text"];
        }
        if ([type isEqualToString:@"content_block_stop"] && [_blocks.lastObject[@"type"] isEqual:@"tool_use"]) {
            NSMutableDictionary *block = _blocks.lastObject;
            [_calls addObject:@{ @"id": text_in(block[@"id"]), @"name": text_in(block[@"name"]), @"arguments": text_in(block[@"partial_json"]) }];
            NSData *input = [text_in(block[@"partial_json"]) dataUsingEncoding:NSUTF8StringEncoding];
            block[@"input"] = dictionary(input.length ? [NSJSONSerialization JSONObjectWithData:input options:0 error:nil] : nil) ?: @{};
            [block removeObjectForKey:@"partial_json"];
        }
        if ([type isEqualToString:@"message_delta"]) stop = delta[@"stop_reason"];
    } else if (self.wire == LUNA_WIRE_RESPONSES) {
        NSDictionary *response = dictionary(json[@"response"]) ?: @{};
        NSString *type = text_in(json[@"type"]);
        if ([type isEqualToString:@"response.output_text.delta"]) text = json[@"delta"];
        if ([type isEqualToString:@"response.output_item.done"] && dictionary(json[@"item"])) {
            /* Nothing is stored there, so its ids mean nothing. */
            NSMutableDictionary *item = [json[@"item"] mutableCopy];
            [item removeObjectsForKeys:@[ @"id", @"status" ]];
            [_blocks addObject:item];
            if ([item[@"type"] isEqual:@"function_call"])
                [_calls addObject:@{ @"id": text_in(item[@"call_id"]), @"name": text_in(item[@"name"]), @"arguments": text_in(item[@"arguments"]) }];
        }
        if ([type isEqualToString:@"response.completed"]) [self count:dictionary(response[@"usage"])];
        if ([type isEqualToString:@"response.failed"]) _failure = luna_failure_text(response);
        if ([type isEqualToString:@"error"]) _failure = luna_failure_text(json);
        if ([type isEqualToString:@"response.incomplete"] && dictionary(response[@"incomplete_details"])) {
            stop = response[@"incomplete_details"][@"reason"];
            if ([stop isEqual:@"max_output_tokens"]) stop = @"length";
        }
    } else {
        [self count:dictionary(json[@"usage"])];
        NSArray *choices = json[@"choices"];
        NSDictionary *choice = [choices isKindOfClass:NSArray.class] ? dictionary(choices.firstObject) : nil;
        if (!choice) return;
        NSDictionary *delta = dictionary(choice[@"delta"]);
        text = delta[@"content"];
        /* DeepSeek, Kimi and OpenRouter want the reasoning back with the results of the tools. */
        if (text_in(delta[@"reasoning_content"]).length)
            _message[@"reasoning_content"] = [text_in(_message[@"reasoning_content"]) stringByAppendingString:delta[@"reasoning_content"]];
        if ([delta[@"reasoning_details"] isKindOfClass:NSArray.class])
            _message[@"reasoning_details"] = [_message[@"reasoning_details"] ?: @[] arrayByAddingObjectsFromArray:delta[@"reasoning_details"]];
        for (NSDictionary *piece in [delta[@"tool_calls"] isKindOfClass:NSArray.class] ? delta[@"tool_calls"] : @[])
            if (dictionary(piece)) [self piece:piece];
        stop = choice[@"finish_reason"];
    }
    if ([stop isKindOfClass:NSString.class]) _stop = stop;
    if ([text isKindOfClass:NSString.class] && [text length]) [self add:text];
}

/* A part of a call of chat completions. Some servers send whole calls without an index. */
- (void)piece:(NSDictionary *)piece {
    NSNumber *index = [piece[@"index"] isKindOfClass:NSNumber.class] ? piece[@"index"] : nil;
    NSMutableDictionary *call = nil;
    for (NSMutableDictionary *one in _blocks)
        if (index && [one[@"index"] isEqual:index]) call = one;
    NSDictionary *function = dictionary(piece[@"function"]);
    if (!call || (text_in(piece[@"id"]).length && text_in(call[@"id"]).length && ![piece[@"id"] isEqual:call[@"id"]])) {
        call = [piece mutableCopy];
        call[@"function"] = [@{ @"name": text_in(function[@"name"]), @"arguments": text_in(function[@"arguments"]) } mutableCopy];
        if (!text_in(call[@"id"]).length) call[@"id"] = [@"call_" stringByAppendingString:[NSUUID.UUID.UUIDString substringToIndex:8]];
        call[@"type"] = @"function";
        [_blocks addObject:call];
        return;
    }
    call[@"function"][@"arguments"] = [call[@"function"][@"arguments"] stringByAppendingString:text_in(function[@"arguments"])];
}

/* Guard held. */
- (NSMutableDictionary *)turn {
    if (!_turn) {
        _turn = [@{ @"role": @(LUNA_ROLE_LUNA), @"text": @"", @"provider": self.provider, @"model": self.model } mutableCopy];
        [self.chat[@"turns"] addObject:_turn];
    }
    return _turn;
}

- (void)add:(NSString *)text {
    if (_summary) {
        [_summary appendString:text];
        return;
    }
    @synchronized(guard) {
        if (answering != self) return;
        NSMutableDictionary *turn = [self turn];
        NSString *before = turn[@"text"];
        /* What comes after a tool is another paragraph. */
        if (_steps.count && before.length && before.length == _begun && ![before hasSuffix:@"\n"]) before = [before stringByAppendingString:@"\n\n"];
        turn[@"text"] = [before stringByAppendingString:text];
        if (_told) return;
        _told = YES;
    }
    /* Words arrive faster than they are worth drawing. */
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        @synchronized(guard) { self->_told = NO; }
        if ([self running]) luna_post(LUNA_ANSWER, @"");
    });
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    (void)task;
    if (_status == 200 && _line.length) [self event:_line];
    [session finishTasksAndInvalidate];
    if (_status == 200 && !error && !_failure && [self usesTools]) return;
    if (![self again]) [self over:error];
}

/* ---- tools: the model asks, the person allows, the results go back and the model goes on */

- (BOOL)usesTools {
    if (!is_claude(self.wire) && self.wire != LUNA_WIRE_RESPONSES)
        for (NSDictionary *call in _blocks)
            [_calls addObject:@{ @"id": call[@"id"], @"name": call[@"function"][@"name"], @"arguments": call[@"function"][@"arguments"] }];
    /* A call that was cut in the middle does not run. */
    if (!_calls.count || ![self running] || [_stop isEqualToString:@"max_tokens"] || [_stop isEqualToString:@"length"] ||
        (is_claude(self.wire) && ![_stop isEqualToString:@"tool_use"])) return NO;
    if (is_claude(self.wire)) {
        NSMutableArray *content = [NSMutableArray array];
        for (NSDictionary *block in _blocks)
            if (![block[@"type"] isEqual:@"text"] || text_in(block[@"text"]).length) [content addObject:block];
        [_steps addObject:@{ @"role": @"assistant", @"content": content }];
    } else if (self.wire == LUNA_WIRE_RESPONSES) {
        [_steps addObjectsFromArray:_blocks];
    } else {
        NSString *said;
        @synchronized(guard) { said = [text_in(_turn[@"text"]) substringFromIndex:MIN(_begun, [_turn[@"text"] length])]; }
        for (NSMutableDictionary *call in _blocks) [call removeObjectForKey:@"index"];
        _message[@"role"] = @"assistant";
        _message[@"content"] = said ?: @"";
        _message[@"tool_calls"] = _blocks;
        [_steps addObject:_message];
    }
    _results = [NSMutableArray array];
    ++_rounds;
    [self next];
    return YES;
}

- (void)next {
    if (![self running]) return;
    if (_results.count == _calls.count) {
        if (is_claude(self.wire)) [_steps addObject:@{ @"role": @"user", @"content": _results }];
        else [_steps addObjectsFromArray:_results];
        luna_post(LUNA_STEP, @"");
        [self send];
        return;
    }
    BOOL here = NO;
    NSDictionary *call = _calls[_results.count];
    NSDictionary *tool = nil;
    for (NSDictionary *one in _tools)
        if ([one[@"name"] isEqual:call[@"name"]]) tool = one;
    NSData *data = [call[@"arguments"] dataUsingEncoding:NSUTF8StringEncoding];
    NSDictionary *arguments = data.length ? dictionary([NSJSONSerialization JSONObjectWithData:data options:0 error:nil]) : @{};
    if (!tool || !arguments) {
        [self result:tool ? @"The arguments are not valid JSON." : @"There is no such tool." failed:YES];
        return;
    }
    if (_rounds > MOST_ROUNDS) {
        [self result:@"Too many tools in one answer. Answer with what you have." failed:YES];
        return;
    }
    if (tool[@"jev"]) {
        [self run:tool with:arguments];
        return;
    }
    @synchronized(guard) {
        if (answering != self) return;
        self.wanted = tool;
        self.given = arguments;
        self.arguments = call[@"arguments"];
        here = self.chat == current;
    }
    /* Another conversation is open: nobody there can decide about this one. */
    if (here) luna_post(LUNA_TOOL_ASKS, @"");
    else [self decided:0];
}

/* Guard held. */
- (void)log:(NSString *)name {
    NSMutableDictionary *turn = [self turn];
    turn[@"steps"] = [turn[@"steps"] ?: @[] arrayByAddingObject:name];
}

- (NSDictionary *)take {
    @synchronized(guard) {
        NSDictionary *tool = answering == self ? self.wanted : nil;
        self.wanted = nil;
        return tool;
    }
}

- (void)decided:(int32_t)yes {
    NSDictionary *tool = [self take];
    if (!tool) return;
    if (yes) [self run:tool with:self.given];
    else [self result:@"The person did not allow this. Do not try it again in another way; go on without it." failed:YES];
}

/* What the program did itself. */
- (void)done:(NSString *)text failed:(BOOL)failed {
    NSDictionary *tool = [self take];
    if (!tool) return;
    @synchronized(guard) {
        if ([tool[@"name"] isEqualToString:@"save_document"])
            [self log:failed ? @"failed/file" : [@"file/" stringByAppendingString:text]];
        else [self log:[@"phone/" stringByAppendingString:tool[@"name"]]];
    }
    [self result:text failed:failed];
}

/* The question is the end of the answer. */
- (void)endWith:(NSString *)question {
    if (![self take]) return;
    @synchronized(guard) {
        if (![text_in([self turn][@"text"]) containsString:question]) {
            _begun = [_turn[@"text"] length];
            if (_begun && _steps.count == 0) question = [@"\n\n" stringByAppendingString:question];
        } else {
            question = @"";
        }
    }
    if (question.length) [self add:question];
    _status = 200;
    _stop = nil;
    [self over:nil];
}

- (void)page:(NSString *)address {
    NSDictionary *tool = [self take];
    if (!tool) return;
    @synchronized(guard) {
        NSString *subject = [[address componentsSeparatedByCharactersInSet:[NSCharacterSet characterSetWithCharactersInString:@"?#"]] firstObject];
        if ([tool[@"name"] isEqualToString:@"search_public_web"])
            [self log:[@"web/" stringByAppendingString:[subject substringToIndex:MIN(subject.length, 100)]]];
        else [self log:[@"phone/" stringByAppendingString:tool[@"name"]]];
        [self turn][@"outside"] = @YES;
    }
    LunaTold finished = ^(NSString *text, BOOL failed) {
        dispatch_async(dispatch_get_main_queue(), ^{ [self result:text failed:failed]; });
    };
    if ([tool[@"name"] isEqualToString:@"search_public_web"]) luna_search(address, finished);
    else luna_page(address, finished);
}

- (void)run:(NSDictionary *)tool with:(NSDictionary *)arguments {
    NSString *name = tool[@"jev"] ? @"jev" : [NSString stringWithFormat:@"%@ \u00b7 %@", tool[@"label"], tool[@"tool"]];
    @synchronized(guard) {
        if (answering != self) return;
        [self log:name];
        if (!tool[@"jev"]) [self turn][@"outside"] = @YES;
    }
    luna_post(LUNA_STEP, name);
    LunaTold told = ^(NSString *text, BOOL failed) {
        dispatch_async(dispatch_get_main_queue(), ^{ [self result:text failed:failed]; });
    };
    if (tool[@"jev"]) luna_jev_run(arguments, told);
    else luna_tool_run(tool, arguments, told);
}

- (void)result:(NSString *)text failed:(BOOL)failed {
    if (![self running]) return;
    NSString *number = _calls[_results.count][@"id"];
    if (text.length > 24000) text = [[text substringToIndex:24000] stringByAppendingString:@"\n[cut here]"];
    if (!text.length) text = @"(nothing)";
    if (is_claude(self.wire))
        [_results addObject:@{ @"type": @"tool_result", @"tool_use_id": number, @"content": text, @"is_error": @(failed) }];
    else if (self.wire == LUNA_WIRE_RESPONSES)
        [_results addObject:@{ @"type": @"function_call_output", @"call_id": number, @"output": text }];
    else
        [_results addObject:@{ @"role": @"tool", @"tool_call_id": number, @"content": text }];
    [self next];
}

/* ---- the end */

/* Whether the summary was kept. */
- (BOOL)summarized {
    NSString *summary = [_summary stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
    if (!summary.length) return NO;
    @synchronized(guard) {
        self.chat[@"summary"] = summary;
        self.chat[@"from"] = @(self.compacting);
        forget_count(self.chat);
        save(self.chat);
    }
    luna_post(LUNA_COMPACTED, @"");
    return YES;
}

- (void)over:(NSError *)error {
    [self rest];
    const BOOL refused = [_stop isEqualToString:@"refusal"] || [_stop isEqualToString:@"content_filter"];
    BOOL here;
    @synchronized(guard) {
        if (answering != self) return;
        answering = nil;
        /* Half of an answer that was declined is not an answer. */
        if (refused && _turn) [self.chat[@"turns"] removeObjectIdenticalTo:_turn];
        /* A model may have nothing to add to what its tools did. */
        if (_turn && ![_turn[@"text"] length] && !refused) {
            if (_status == 200 && !error && !_failure) {
                _turn[@"text"] = luna_language() == 1 ? @"Done." : @"Pronto.";
            } else {
                [self.chat[@"turns"] removeObjectIdenticalTo:_turn];
                _turn = nil;
            }
        }
        if (_turn && _first && !refused) {
            self.chat[@"used"] = @(_first + tokens_in(_turn[@"text"]));
            self.chat[@"counted"] = @([self.chat[@"turns"] count]);
        }
        if (_turn) touched(self.chat);
        here = self.chat == current;
    }
    if (_summary && _status == 200 && !error && !_failure && !refused && [self summarized]) return;
    if (!here) {
        luna_post(LUNA_ANSWER, @"");
    } else if (_status && _status != 200) {
        fail(luna_failure_kind(_status), luna_failure_text([NSJSONSerialization JSONObjectWithData:_body options:0 error:nil]));
    } else if (error) {
        fail(@"network", error.localizedDescription);
    } else if (_failure) {
        fail(@"server", _failure);
    } else if (refused) {
        fail(@"refused", @"");
    } else if (!_turn) {
        fail(@"empty", @"");
    } else {
        luna_post(LUNA_ANSWERED, [_stop isEqualToString:@"max_tokens"] || [_stop isEqualToString:@"length"] ? @"length" : @"");
    }
}
@end

static Answer *asked_by(void) {
    @synchronized(guard) { return answering; }
}

const char *luna_tool_asked(int32_t part) {
    @autoreleasepool {
        @synchronized(guard) {
            NSDictionary *tool = answering.wanted;
            NSString *name = part == 0 ? tool[@"label"] : part == 1 ? tool[@"tool"] : part == 2 ? answering.arguments : tool[@"server"];
            return luna_lend(name ?: @"");
        }
    }
}

const char *luna_tool_arg(const char *name) {
    @autoreleasepool {
        id value;
        @synchronized(guard) { value = answering.wanted ? answering.given[luna_string(name)] : nil; }
        if ([value isKindOfClass:NSArray.class]) {
            NSMutableArray *lines = [NSMutableArray array];
            for (id one in value)
                [lines addObject:[[one description] stringByReplacingOccurrencesOfString:@"\n" withString:@" "]];
            value = [lines componentsJoinedByString:@"\n"];
        }
        if ([value isKindOfClass:NSNumber.class]) value = [value stringValue];
        return luna_lend([value isKindOfClass:NSString.class] ? value : @"");
    }
}

void luna_tool_answer(int32_t yes) {
    Answer *answer = asked_by();
    dispatch_async(dispatch_get_main_queue(), ^{ [answer decided:yes]; });
}

void luna_tool_result(const char *text, int32_t failed) {
    @autoreleasepool {
        Answer *answer = asked_by();
        NSString *said = luna_string(text);
        dispatch_async(dispatch_get_main_queue(), ^{ [answer done:said failed:failed != 0]; });
    }
}

void luna_tool_end(const char *question) {
    @autoreleasepool {
        Answer *answer = asked_by();
        NSString *said = luna_string(question);
        dispatch_async(dispatch_get_main_queue(), ^{ [answer endWith:said]; });
    }
}

void luna_tool_page(const char *address) {
    @autoreleasepool {
        Answer *answer = asked_by();
        NSString *where = luna_string(address);
        dispatch_async(dispatch_get_main_queue(), ^{ [answer page:where]; });
    }
}

static NSMutableArray<NSDictionary *> *offered; /* for the next question; the program's thread */

void luna_tool(const char *name, const char *about, const char *schema) {
    @autoreleasepool {
        if (!offered) offered = [NSMutableArray array];
        NSData *data = [luna_string(schema) dataUsingEncoding:NSUTF8StringEncoding];
        NSString *called = luna_string(name);
        [offered addObject:@{ @"name": called, @"tool": called, @"label": @"", @"description": luna_string(about),
                              @"schema": [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] ?: @{ @"type": @"object" } }];
    }
}

/* Guard held. */
static NSString *remembered(Chat *chat, NSString *system) {
    NSString *summary = part_of(chat, @"summary");
    return !first_sent(chat) ? system
        : [system stringByAppendingFormat:@"\n\nThe conversation so far was long. This is its summary, for you to go on from:\n%@", summary];
}

static void begin(NSString *who, int32_t wire, NSString *where, NSString *name, NSString *level, NSString *how,
                  NSArray *turns, NSUInteger compacting) {
    Answer *answer = [[Answer alloc] init];
    @synchronized(guard) { answer.chat = current; }
    answer.provider = who;
    answer.model = name;
    answer.wire = wire;
    answer.compacting = compacting;
    answer.phone = compacting || !offered ? @[] : offered;
    offered = nil;
    __weak Answer *weakAnswer = answer;
    answer.ask = ^(NSString *tried, NSArray *steps, NSArray *tools) {
        Answer *active = weakAnswer;
        if (active && !compacting && (steps.count || tools.count || !active.phone.count)) {
            NSInteger rules = section_tokens(how, @"memory");
            NSInteger skills = section_tokens(how, @"skills") + section_tokens(how, @"skill");
            NSInteger system = MAX(0,tokens_in(how) - rules - skills);
            NSInteger native = tools.count ? payload_tokens(tools_for(wire,active.phone)) : 0;
            NSInteger dynamic = MAX(0,payload_tokens(tools_for(wire,tools)) - native);
            @synchronized(guard) {
                active.chat[@"profile"] = @[@(system),@(native),@(rules),@(skills),@(dynamic),@(payload_tokens(steps)),@(payload_tokens(turns))];
            }
        }
        return question(who, wire, where, name, tried, how, turns, steps, tools);
    };
    if (!answer.ask(level, @[], @[])) {
        fail(@"address", @"");
        return;
    }
    /* The ChatGPT plan steps down through "low". */
    answer.efforts = [NSMutableArray arrayWithObject:level];
    if (wire == LUNA_WIRE_RESPONSES && level.length && ![level isEqualToString:@"low"]) [answer.efforts addObject:@"low"];
    if (level.length) [answer.efforts addObject:@""];
    @synchronized(guard) { answering = answer; }
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([answer running]) [answer start];
    });
}

void luna_ask(const char *provider, int32_t wire, const char *base, const char *model, const char *effort,
              const char *system) {
    @autoreleasepool {
        luna_ask_stop();
        NSMutableArray *turns;
        NSString *how;
        @synchronized(guard) {
            turns = [messages(current, [current[@"turns"] count]) mutableCopy];
            how = remembered(current, luna_string(system));
        }
        /* No model goes on from its own words. */
        while (turns.count && ![turns.lastObject[@"role"] isEqualToString:@"user"]) [turns removeLastObject];
        begin(luna_string(provider), wire, luna_string(base), luna_string(model), luna_string(effort), how, turns, 0);
    }
}

int32_t luna_compact(const char *provider, int32_t wire, const char *base, const char *model) {
    @autoreleasepool {
        luna_ask_stop();
        NSMutableArray *turns;
        NSString *how;
        NSUInteger keep = 0;
        @synchronized(guard) {
            NSArray *all = current[@"turns"];
            /* The last question and what follows it stay as they are. */
            for (NSUInteger i = 0; i < all.count; ++i)
                if ([all[i][@"role"] intValue] == LUNA_ROLE_PERSON) keep = i;
            if (keep <= first_sent(current)) return 0;
            turns = [messages(current, keep) mutableCopy];
            how = remembered(current, @"You summarize conversations between a person and Luna, their assistant, so that Luna can go on "
                                       @"without the original text.");
        }
        NSString *please = @"Summarize the whole conversation so far for yourself, in the language it is in. Keep every fact about the "
                           @"person, names, dates, numbers, decisions, preferences, what was tried, the exact text or code that is still "
                           @"in use, and what is still open. Leave out small talk. Write only the summary.";
        if ([turns.lastObject[@"role"] isEqualToString:@"user"])
            turns[turns.count - 1] = @{ @"role": @"user", @"content": [NSString stringWithFormat:@"%@\n\n%@", turns.lastObject[@"content"], please] };
        else
            [turns addObject:@{ @"role": @"user", @"content": please }];
        begin(luna_string(provider), wire, luna_string(base), luna_string(model), @"", how, turns, keep);
        return 1;
    }
}

void luna_ask_stop(void) {
    @autoreleasepool {
        Answer *answer;
        @synchronized(guard) { answer = answering; }
        [answer stop];
    }
}

int32_t luna_asking(void) {
    @synchronized(guard) { return !answering ? 0 : answering.chat == current ? 1 : 2; }
}

/* What is asked for last is what is told. */
static _Atomic(int) listing;

void luna_models(const char *provider, int32_t wire, const char *base) {
    @autoreleasepool {
        const int turn = ++listing;
        NSString *who = luna_string(provider);
        NSMutableURLRequest *request = request_to(luna_string(provider), luna_string(base),
                                                  is_claude(wire) ? @"/models?limit=100" : @"/models", wire);
        if (!request) {
            fail(@"address", @"");
            return;
        }
        request.timeoutInterval = 20;
        NSURLSession *session = [NSURLSession sessionWithConfiguration:NSURLSessionConfiguration.ephemeralSessionConfiguration];
        [[session dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
            [session finishTasksAndInvalidate];
            if (turn != listing) return;
            const NSInteger status = [response isKindOfClass:NSHTTPURLResponse.class] ? ((NSHTTPURLResponse *)response).statusCode : 0;
            NSDictionary *json = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
            if (error || !status) {
                fail(@"network", error.localizedDescription);
                return;
            }
            if (status != 200) {
                fail(luna_failure_kind(status), luna_failure_text(json));
                return;
            }
            NSMutableArray<NSArray<NSString *> *> *lines = [NSMutableArray array];
            NSArray *all = [json isKindOfClass:NSDictionary.class] ? json[@"data"] : nil;
            if (![all isKindOfClass:NSArray.class]) all = @[];
            for (NSDictionary *model in all) {
                NSString *name = [model isKindOfClass:NSDictionary.class] ? model[@"id"] : nil;
                if (![name isKindOfClass:NSString.class] || !name.length) continue;
                if ([name hasPrefix:@"models/"]) name = [name substringFromIndex:7]; /* Gemini */
                NSString *shown = [model[@"display_name"] isKindOfClass:NSString.class] ? model[@"display_name"] : name;
                [lines addObject:@[ name, shown ]];
            }
            /* Anthropic lists the newest first; the others have no order that means something. */
            if (!is_claude(wire))
                [lines sortUsingComparator:^NSComparisonResult(NSArray *a, NSArray *b) { return [a[0] compare:b[0]]; }];
            keep_windows(who, all);
            luna_keep(lines);
            luna_post(LUNA_MODELS, @"");
        }] resume];
    }
}

/* ---- text of the program and to other apps */

static NSString *held[LUNA_HOLDS]; /* the program's thread */

void luna_hold(int32_t place, const char *text) {
    @autoreleasepool {
        if (place >= 0 && place < LUNA_HOLDS) held[place] = luna_string(text);
    }
}

const char *luna_held(int32_t place) {
    @autoreleasepool { return luna_lend(place >= 0 && place < LUNA_HOLDS && held[place] ? held[place] : @""); }
}

int32_t luna_save_document(const char *name, const char *text) {
    @autoreleasepool {
        NSString *leaf = luna_string(name);
        NSData *data = [luna_string(text) dataUsingEncoding:NSUTF8StringEncoding];
        if (!data.length || data.length > 262144 || leaf.length > 120 || [leaf hasPrefix:@"."]
            || ![leaf isEqualToString:leaf.lastPathComponent] || [leaf containsString:@":"]
            || [leaf rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location != NSNotFound
            || ![@[@"txt", @"md"] containsObject:leaf.pathExtension.lowercaseString]) return 0;
        NSURL *folder = [NSFileManager.defaultManager URLsForDirectory:NSDocumentDirectory inDomains:NSUserDomainMask].firstObject;
        NSURL *file = [folder URLByAppendingPathComponent:leaf];
        if (!file || ![data writeToURL:file options:NSDataWritingWithoutOverwriting | NSDataWritingFileProtectionComplete error:nil]) return 0;
        dispatch_async(dispatch_get_main_queue(), ^{
            UIViewController *from = luna_top();
            if (!from) return;
            UIActivityViewController *sheet = [[UIActivityViewController alloc] initWithActivityItems:@[file] applicationActivities:nil];
            sheet.popoverPresentationController.sourceView = from.view;
            sheet.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(from.view.bounds), 80, 1, 1);
            [from presentViewController:sheet animated:YES completion:nil];
        });
        return 1;
    }
}

void luna_copy(const char *text) {
    @autoreleasepool {
        NSString *copied = luna_string(text);
        dispatch_async(dispatch_get_main_queue(), ^{ UIPasteboard.generalPasteboard.string = copied; });
    }
}

void luna_share(const char *text) {
    @autoreleasepool {
        NSString *shared = luna_string(text);
        dispatch_async(dispatch_get_main_queue(), ^{
            UIViewController *from = luna_top();
            if (!from) return;
            UIActivityViewController *sheet = [[UIActivityViewController alloc] initWithActivityItems:@[ shared ]
                                                                                applicationActivities:nil];
            sheet.popoverPresentationController.sourceView = from.view;
            sheet.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(from.view.bounds), 80, 1, 1);
            [from presentViewController:sheet animated:YES completion:nil];
        });
    }
}

void luna_permissions(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [UIApplication.sharedApplication openURL:[NSURL URLWithString:UIApplicationOpenSettingsURLString]
                                         options:@{} completionHandler:nil];
    });
}

void luna_tap(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [[[UIImpactFeedbackGenerator alloc] initWithStyle:UIImpactFeedbackStyleLight] impactOccurred];
    });
}

int32_t luna_dark(void) {
    __block BOOL dark = YES;
    dispatch_sync(dispatch_get_main_queue(), ^{
        dark = UIScreen.mainScreen.traitCollection.userInterfaceStyle != UIUserInterfaceStyleLight;
    });
    return dark;
}

#include "peer.inc"

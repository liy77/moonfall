/* The conversations, the settings and the models behind luna.h. A conversation is a file in
 * the app's own folder and a key is in the Keychain; only what is asked goes to the model
 * that the person chose, straight from the phone. */
#import <Foundation/Foundation.h>
#import <Security/Security.h>
#include <arpa/inet.h>
#include <stdatomic.h>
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

int32_t luna_has_key(const char *provider) {
    @autoreleasepool { return luna_secret(luna_string(provider)).length > 0; }
}

BOOL luna_keep_secret(NSString *name, NSString *value) {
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

/* The person and Luna, taking turns from the person on. Guard held. */
static NSArray *messages(Chat *chat) {
    NSMutableArray<NSMutableDictionary *> *out = [NSMutableArray array];
    NSArray *turns = chat[@"turns"];
    for (NSUInteger i = turns.count > 60 ? turns.count - 60 : 0; i < turns.count; ++i) {
        const int role = [turns[i][@"role"] intValue];
        NSString *text = turns[i][@"text"];
        if (role > LUNA_ROLE_LUNA || !text.length || (!out.count && role != LUNA_ROLE_PERSON)) continue;
        NSString *name = role == LUNA_ROLE_PERSON ? @"user" : @"assistant";
        if ([out.lastObject[@"role"] isEqualToString:name])
            out.lastObject[@"content"] = [NSString stringWithFormat:@"%@\n\n%@", out.lastObject[@"content"], text];
        else
            [out addObject:[@{ @"role": name, @"content": text } mutableCopy]];
    }
    /* No model goes on from its own words. */
    while (out.count && ![out.lastObject[@"role"] isEqualToString:@"user"]) [out removeLastObject];
    return out;
}

static NSString *failure_kind(NSInteger status) {
    if (status == 401 || status == 403) return @"key";
    if (status == 404) return @"model";
    if (status == 402 || status == 429) return @"limit";
    if (status == 503 || status == 529) return @"busy";
    return @"server";
}

/* {"error":{"message":"..."}}, {"error":"..."} or [{"error":...}] */
static NSString *failure_text(id json) {
    if ([json isKindOfClass:NSArray.class]) json = [json firstObject];
    if (![json isKindOfClass:NSDictionary.class]) return @"";
    id error = json[@"error"];
    if ([error isKindOfClass:NSDictionary.class]) error = error[@"message"];
    if (![error isKindOfClass:NSString.class]) error = json[@"message"];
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
}

/* Nil for an address that is not right. */
static NSURLRequest *question(NSString *provider, int32_t wire, NSString *base, NSString *model, NSString *effort,
                              NSString *system, NSArray<NSDictionary *> *turns) {
    NSMutableURLRequest *request = request_to(provider, base, is_claude(wire) ? @"/messages"
        : wire == LUNA_WIRE_RESPONSES ? @"/responses" : @"/chat/completions", wire);
    if (!request) return nil;
    NSMutableDictionary *body = [@{ @"model": model, @"stream": @YES } mutableCopy];
    if (is_claude(wire)) {
        body[@"max_tokens"] = @32000;
        body[@"system"] = system;
        body[@"messages"] = turns;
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
        body[@"input"] = input;
        body[@"store"] = @NO;
        if (effort.length) body[@"reasoning"] = @{ @"effort": effort };
    } else {
        body[@"messages"] = [@[ @{ @"role": @"system", @"content": system } ] arrayByAddingObjectsFromArray:turns];
        tune(body, request, provider, effort);
    }
    request.HTTPBody = [NSJSONSerialization dataWithJSONObject:body options:0 error:nil];
    request.HTTPMethod = @"POST";
    [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
    [request setValue:@"text/event-stream" forHTTPHeaderField:@"Accept"];
    return request;
}

static void fail(NSString *kind, NSString *text) {
    if (!text) text = @"";
    @synchronized(guard) { problem = text.length > 400 ? [text substringToIndex:400] : text; }
    luna_post(LUNA_ASK_FAILED, kind);
}

@interface Answer : NSObject <NSURLSessionDataDelegate>
@property(nonatomic, strong) Chat *chat;
@property(nonatomic, copy) NSString *provider, *model;
@property(nonatomic) int32_t wire;
@property(nonatomic, strong) NSURLSession *session;
/* The same question with another effort. */
@property(nonatomic, copy) NSURLRequest *(^ask)(NSString *effort);
@property(nonatomic, strong) NSMutableArray<NSString *> *efforts; /* the ones still to try */
@end

static Answer *answering; /* guard */

@implementation Answer {
    NSMutableData *_line, *_body;
    NSMutableDictionary *_turn;
    NSInteger _status;
    NSString *_stop, *_failure;
    BOOL _told, _refreshed;
    UIBackgroundTaskIdentifier _task;
}

- (void)start {
    /* Leaving the app does not cut the answer. */
    _task = [UIApplication.sharedApplication beginBackgroundTaskWithName:@"answer" expirationHandler:^{ [self stop]; }];
    [self send];
}

- (void)send {
    NSURLRequest *request = self.ask(self.efforts.firstObject);
    _status = 0;
    _line = [NSMutableData data];
    _body = [NSMutableData data];
    NSURLSessionConfiguration *how = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    how.timeoutIntervalForRequest = 180; /* a model may think for a while before the first word */
    how.waitsForConnectivity = NO;
    self.session = [NSURLSession sessionWithConfiguration:how delegate:self delegateQueue:nil];
    [[self.session dataTaskWithRequest:request] resume];
}

/* Whether a refusal has another try: without an effort that the model does not take, or with a
 * new token for the ChatGPT account. */
- (BOOL)again {
    if (_turn || ![self running]) return NO;
    if (self.wire == LUNA_WIRE_RESPONSES && _status == 401 && !_refreshed) {
        _refreshed = YES;
        luna_chatgpt_refresh(^(BOOL renewed) {
            if (renewed && [self running]) [self send];
            else [self over:nil];
        });
        return YES;
    }
    if ((_status != 400 && _status != 422) || self.efforts.count < 2) return NO;
    NSString *said = [[NSString alloc] initWithData:_body encoding:NSUTF8StringEncoding].lowercaseString ?: @"";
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

- (void)event:(NSData *)line {
    if (line.length < 7 || memcmp(line.bytes, "data:", 5)) return;
    NSDictionary *json = [NSJSONSerialization JSONObjectWithData:[line subdataWithRange:NSMakeRange(5, line.length - 5)]
                                                         options:0 error:nil];
    if (![json isKindOfClass:NSDictionary.class]) return; /* [DONE] */
    if (json[@"error"] && json[@"error"] != NSNull.null) {
        _failure = failure_text(json);
        return;
    }
    id text = nil, stop = nil;
    if (is_claude(self.wire)) {
        NSDictionary *delta = json[@"delta"];
        if ([json[@"type"] isEqual:@"content_block_delta"] && [delta[@"type"] isEqual:@"text_delta"]) text = delta[@"text"];
        if ([json[@"type"] isEqual:@"message_delta"]) stop = delta[@"stop_reason"];
    } else if (self.wire == LUNA_WIRE_RESPONSES) {
        NSDictionary *response = [json[@"response"] isKindOfClass:NSDictionary.class] ? json[@"response"] : @{};
        if ([json[@"type"] isEqual:@"response.output_text.delta"]) text = json[@"delta"];
        if ([json[@"type"] isEqual:@"response.failed"]) _failure = failure_text(response);
        if ([json[@"type"] isEqual:@"error"]) _failure = failure_text(json);
        if ([json[@"type"] isEqual:@"response.incomplete"] && [response[@"incomplete_details"] isKindOfClass:NSDictionary.class]) {
            stop = response[@"incomplete_details"][@"reason"];
            if ([stop isEqual:@"max_output_tokens"]) stop = @"length";
        }
    } else {
        NSArray *choices = json[@"choices"];
        NSDictionary *choice = [choices isKindOfClass:NSArray.class] ? choices.firstObject : nil;
        if (![choice isKindOfClass:NSDictionary.class]) return;
        NSDictionary *delta = choice[@"delta"];
        if ([delta isKindOfClass:NSDictionary.class]) text = delta[@"content"];
        stop = choice[@"finish_reason"];
    }
    if ([stop isKindOfClass:NSString.class]) _stop = stop;
    if ([text isKindOfClass:NSString.class] && [text length]) [self add:text];
}

- (void)add:(NSString *)text {
    @synchronized(guard) {
        if (answering != self) return;
        if (!_turn) {
            _turn = [@{ @"role": @(LUNA_ROLE_LUNA), @"text": @"", @"provider": self.provider, @"model": self.model } mutableCopy];
            [self.chat[@"turns"] addObject:_turn];
        }
        _turn[@"text"] = [_turn[@"text"] stringByAppendingString:text];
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
    if (![self again]) [self over:error];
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
        if (_turn) touched(self.chat);
        here = self.chat == current;
    }
    if (!here) {
        luna_post(LUNA_ANSWER, @"");
    } else if (_status && _status != 200) {
        fail(failure_kind(_status), failure_text([NSJSONSerialization JSONObjectWithData:_body options:0 error:nil]));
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

void luna_ask(const char *provider, int32_t wire, const char *base, const char *model, const char *effort,
              const char *system) {
    @autoreleasepool {
        luna_ask_stop();
        NSString *who = luna_string(provider), *where = luna_string(base), *name = luna_string(model);
        NSString *level = luna_string(effort), *how = luna_string(system);
        Answer *answer = [[Answer alloc] init];
        NSArray *turns;
        @synchronized(guard) {
            answer.chat = current;
            turns = messages(current);
        }
        answer.provider = who;
        answer.model = name;
        answer.wire = wire;
        answer.ask = ^(NSString *tried) { return question(who, wire, where, name, tried, how, turns); };
        if (!answer.ask(level)) {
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
                fail(failure_kind(status), failure_text(json));
                return;
            }
            NSMutableArray<NSArray<NSString *> *> *lines = [NSMutableArray array];
            NSArray *all = [json isKindOfClass:NSDictionary.class] ? json[@"data"] : nil;
            for (NSDictionary *model in [all isKindOfClass:NSArray.class] ? all : @[]) {
                NSString *name = [model isKindOfClass:NSDictionary.class] ? model[@"id"] : nil;
                if (![name isKindOfClass:NSString.class] || !name.length) continue;
                if ([name hasPrefix:@"models/"]) name = [name substringFromIndex:7]; /* Gemini */
                NSString *shown = [model[@"display_name"] isKindOfClass:NSString.class] ? model[@"display_name"] : name;
                [lines addObject:@[ name, shown ]];
            }
            /* Anthropic lists the newest first; the others have no order that means something. */
            if (!is_claude(wire))
                [lines sortUsingComparator:^NSComparisonResult(NSArray *a, NSArray *b) { return [a[0] compare:b[0]]; }];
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

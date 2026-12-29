/* Remote MCP servers (Streamable HTTP), whose tools a model may use in a conversation. A server
 * gets the arguments that the model wrote and its own token, and nothing else of the phone. */
#import <Foundation/Foundation.h>
#include "inside.h"

/* ---- lists that the person edits: skills, servers and models. Each row has an "id". */

static NSString *list_name(const char *list) { return [@"luna.list." stringByAppendingString:luna_string(list)]; }

NSArray<NSDictionary *> *luna_list(NSString *list) {
    NSArray *rows = [NSUserDefaults.standardUserDefaults arrayForKey:[@"luna.list." stringByAppendingString:list]];
    return rows ?: @[];
}

int32_t luna_rows(const char *list) {
    @autoreleasepool { return (int32_t)luna_list(luna_string(list)).count; }
}

const char *luna_row(const char *list, int32_t index, const char *field) {
    @autoreleasepool {
        NSArray *rows = luna_list(luna_string(list));
        return luna_lend(index >= 0 && index < (int32_t)rows.count ? rows[index][luna_string(field)] ?: @"" : @"");
    }
}

void luna_row_set(const char *list, int32_t index, const char *field, const char *value) {
    @autoreleasepool {
        NSMutableArray *rows = [luna_list(luna_string(list)) mutableCopy];
        if (index < 0 || index > (int32_t)rows.count) return;
        if (index == (int32_t)rows.count) [rows addObject:@{ @"id": NSUUID.UUID.UUIDString }];
        NSMutableDictionary *row = [rows[index] mutableCopy];
        row[luna_string(field)] = luna_string(value);
        rows[index] = row;
        [NSUserDefaults.standardUserDefaults setObject:rows forKey:list_name(list)];
    }
}

void luna_row_delete(const char *list, int32_t index) {
    @autoreleasepool {
        NSMutableArray *rows = [luna_list(luna_string(list)) mutableCopy];
        if (index < 0 || index >= (int32_t)rows.count) return;
        luna_keep_secret([@"mcp." stringByAppendingString:rows[index][@"id"]], @"");
        [rows removeObjectAtIndex:index];
        [NSUserDefaults.standardUserDefaults setObject:rows forKey:list_name(list)];
    }
}

/* ---- one request: the reply is JSON, or a stream of events that has it */

typedef void (^Reply)(NSInteger status, NSDictionary *json, NSHTTPURLResponse *response, NSError *error);

@interface McpCall : NSObject <NSURLSessionDataDelegate>
@property(nonatomic, copy) Reply done;
@property(nonatomic, strong) NSNumber *number; /* nil for a notification */
@end

@implementation McpCall {
    NSMutableData *_data;
    NSHTTPURLResponse *_response;
}

- (void)send:(NSURLRequest *)request {
    _data = [NSMutableData data];
    NSURLSessionConfiguration *how = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    how.timeoutIntervalForRequest = 60;
    how.timeoutIntervalForResource = 180;
    [[[NSURLSession sessionWithConfiguration:how delegate:self delegateQueue:nil] dataTaskWithRequest:request] resume];
}

- (void)finish:(NSDictionary *)json error:(NSError *)error {
    Reply done = self.done;
    self.done = nil;
    if (done) done(_response.statusCode, json, _response, error);
}

/* The token goes to the address that the person typed and nowhere else. */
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
    _response = [response isKindOfClass:NSHTTPURLResponse.class] ? (NSHTTPURLResponse *)response : nil;
    completion(NSURLSessionResponseAllow);
}

- (NSDictionary *)answerIn:(NSData *)data {
    id json = data.length ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
    for (id one in [json isKindOfClass:NSArray.class] ? json : json ? @[ json ] : @[])
        if ([one isKindOfClass:NSDictionary.class] && (one[@"result"] || one[@"error"]) &&
            (!self.number || [one[@"id"] isEqual:self.number] || one[@"error"])) return one;
    return nil;
}

/* The data of the events that are whole. */
- (NSDictionary *)streamed {
    NSString *text = [[NSString alloc] initWithData:_data encoding:NSUTF8StringEncoding];
    text = [text stringByReplacingOccurrencesOfString:@"\r\n" withString:@"\n"];
    for (NSString *event in [text componentsSeparatedByString:@"\n\n"]) {
        NSMutableString *data = [NSMutableString string];
        for (NSString *line in [event componentsSeparatedByString:@"\n"])
            if ([line hasPrefix:@"data:"]) [data appendString:[line substringFromIndex:5]];
        NSDictionary *found = [self answerIn:[data dataUsingEncoding:NSUTF8StringEncoding]];
        if (found) return found;
    }
    return nil;
}

- (BOOL)isStream { return [[_response valueForHTTPHeaderField:@"Content-Type"] hasPrefix:@"text/event-stream"]; }

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    (void)task;
    [_data appendData:data];
    if (_data.length > 8 << 20) {
        [session invalidateAndCancel];
        return;
    }
    /* A server may leave the stream open after the answer. */
    if (![self isStream] || !memchr(data.bytes, '\n', data.length)) return;
    NSDictionary *found = [self streamed];
    if (!found) return;
    [self finish:found error:nil];
    [session invalidateAndCancel];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    (void)task;
    [self finish:[self isStream] ? [self streamed] : [self answerIn:_data] error:error];
    [session finishTasksAndInvalidate];
}
@end

/* ---- servers */

@interface McpServer : NSObject
@property(nonatomic, copy) NSString *key, *address, *session, *version;
@property(nonatomic, strong) NSArray<NSDictionary *> *tools; /* as the server tells them */
@property(nonatomic, strong) NSDate *failed;                 /* when it last did not answer */
@end
@implementation McpServer
@end

/* What a request came to: "" or why it failed, as in LUNA_ASK_FAILED, with the server's words. */
typedef void (^Told)(NSDictionary *result, NSString *kind, NSString *text);

static NSString *why(NSInteger status, NSError *error) {
    if (error || !status) return @"network";
    if (status == 401 || status == 403) return @"key";
    if (status == 429) return @"limit";
    if (status == 404 || status == 405) return @"address";
    return status == 503 ? @"busy" : @"server";
}

static void request(McpServer *server, NSString *method, NSDictionary *params, BOOL notice, Told told) {
    static _Atomic(int) numbers;
    NSURL *url = luna_safe_url(server.address);
    if (!url) {
        told(nil, @"address", @"");
        return;
    }
    NSMutableDictionary *body = [@{ @"jsonrpc": @"2.0", @"method": method } mutableCopy];
    if (params) body[@"params"] = params;
    McpCall *call = [[McpCall alloc] init];
    if (!notice) body[@"id"] = call.number = @(++numbers);
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url];
    request.HTTPMethod = @"POST";
    request.HTTPBody = [NSJSONSerialization dataWithJSONObject:body options:0 error:nil];
    [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
    [request setValue:@"application/json, text/event-stream" forHTTPHeaderField:@"Accept"];
    if (server.version) [request setValue:server.version forHTTPHeaderField:@"MCP-Protocol-Version"];
    if (server.session) [request setValue:server.session forHTTPHeaderField:@"Mcp-Session-Id"];
    NSString *token = luna_secret([@"mcp." stringByAppendingString:server.key]);
    if (token.length) [request setValue:[@"Bearer " stringByAppendingString:token] forHTTPHeaderField:@"Authorization"];
    call.done = ^(NSInteger status, NSDictionary *json, NSHTTPURLResponse *response, NSError *error) {
        NSString *session = [response valueForHTTPHeaderField:@"Mcp-Session-Id"];
        if (session.length) server.session = session;
        NSDictionary *result = json[@"result"];
        if (status / 100 == 2 && (notice || [result isKindOfClass:NSDictionary.class])) told(notice ? @{} : result, @"", @"");
        else told(nil, status / 100 == 2 && !error ? @"server" : why(status, error), json ? luna_failure_text(json) : error.localizedDescription ?: @"");
    };
    [call send:request];
}

static void list_tools(McpServer *server, NSString *cursor, NSMutableArray *into, Told told) {
    request(server, @"tools/list", cursor ? @{ @"cursor": cursor } : @{}, NO, ^(NSDictionary *result, NSString *kind, NSString *text) {
        if (!result) {
            told(nil, kind, text);
            return;
        }
        for (NSDictionary *tool in [result[@"tools"] isKindOfClass:NSArray.class] ? result[@"tools"] : @[])
            if ([tool isKindOfClass:NSDictionary.class] && [tool[@"name"] isKindOfClass:NSString.class]) [into addObject:tool];
        NSString *next = result[@"nextCursor"];
        if ([next isKindOfClass:NSString.class] && next.length && into.count < 200) {
            list_tools(server, next, into, told);
            return;
        }
        server.tools = into;
        told(result, @"", @"");
    });
}

static void open_server(McpServer *server, Told told) {
    server.session = server.version = nil;
    NSDictionary *hello = @{ @"protocolVersion": @"2025-06-18", @"capabilities": @{},
                             @"clientInfo": @{ @"name": @"MoonFall", @"version": @"1" } };
    request(server, @"initialize", hello, NO, ^(NSDictionary *result, NSString *kind, NSString *text) {
        if (!result) {
            told(nil, kind, text);
            return;
        }
        NSString *version = result[@"protocolVersion"];
        server.version = [version isKindOfClass:NSString.class] ? version : @"2025-06-18";
        request(server, @"notifications/initialized", nil, YES, ^(NSDictionary *done, NSString *no, NSString *words) {
            (void)done, (void)no, (void)words;
            list_tools(server, nil, [NSMutableArray array], told);
        });
    });
}

static NSMutableDictionary<NSString *, McpServer *> *servers; /* open ones, by id; @synchronized on the class */

static McpServer *server_of(NSDictionary *row) {
    @synchronized(McpServer.class) {
        if (!servers) servers = [NSMutableDictionary dictionary];
        McpServer *server = servers[row[@"id"]];
        if (!server || ![server.address isEqualToString:row[@"url"] ?: @""]) {
            server = [[McpServer alloc] init];
            server.key = row[@"id"];
            server.address = row[@"url"] ?: @"";
            servers[server.key] = server;
        }
        return server;
    }
}

int32_t luna_server_key(int32_t index, const char *token) {
    @autoreleasepool {
        NSArray *rows = luna_list(@"servers");
        if (index < 0 || index >= (int32_t)rows.count) return 0;
        NSString *name = [@"mcp." stringByAppendingString:rows[index][@"id"]];
        if (token && *token) luna_keep_secret(name, [luna_string(token)
            stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet]);
        return luna_secret(name).length > 0;
    }
}

void luna_server_check(int32_t index) {
    @autoreleasepool {
        NSArray *rows = luna_list(@"servers");
        if (index < 0 || index >= (int32_t)rows.count) return;
        McpServer *server = server_of(rows[index]);
        open_server(server, ^(NSDictionary *result, NSString *kind, NSString *text) {
            if (!result) {
                luna_set_problem(text);
                luna_post(LUNA_TOOLS, kind);
                return;
            }
            NSMutableArray *lines = [NSMutableArray array];
            for (NSDictionary *tool in server.tools) {
                NSString *about = [tool[@"description"] isKindOfClass:NSString.class] ? tool[@"description"] : @"";
                about = [about stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
                [lines addObject:@[ tool[@"name"], [about componentsSeparatedByString:@"\n"].firstObject ]];
            }
            luna_keep(lines);
            luna_post(LUNA_TOOLS, @"");
        });
    }
}

/* ---- tools of a conversation */

static NSString *wire_name(NSString *name, NSMutableSet *taken) {
    NSCharacterSet *other = [NSCharacterSet characterSetWithCharactersInString:
        @"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-"].invertedSet;
    NSString *plain = [[name componentsSeparatedByCharactersInSet:other] componentsJoinedByString:@"_"];
    if (plain.length > 56) plain = [plain substringToIndex:56];
    NSString *out = plain;
    for (int i = 2; [taken containsObject:out]; ++i) out = [NSString stringWithFormat:@"%@_%d", plain, i];
    [taken addObject:out];
    return out;
}

void luna_tools_gather(NSArray<NSString *> *names, void (^done)(NSArray<NSDictionary *> *tools)) {
    NSMutableArray *on = [NSMutableArray array];
    for (NSDictionary *row in luna_list(@"servers"))
        if ([row[@"on"] isEqual:@"1"]) [on addObject:row];
    dispatch_group_t all = dispatch_group_create();
    for (NSDictionary *row in on) {
        McpServer *server = server_of(row);
        if (server.tools || (server.failed && -server.failed.timeIntervalSinceNow < 60)) continue;
        dispatch_group_enter(all);
        open_server(server, ^(NSDictionary *result, NSString *kind, NSString *text) {
            (void)kind, (void)text;
            server.failed = result ? nil : NSDate.date;
            dispatch_group_leave(all);
        });
    }
    /* A server that does not answer costs its tools, not the conversation. */
    __block BOOL told = NO;
    dispatch_block_t tell = ^{
        if (told) return;
        told = YES;
        NSMutableArray *tools = [NSMutableArray array];
        NSMutableSet *taken = [NSMutableSet setWithArray:names];
        [taken addObject:@"ask_jev"];
        for (NSDictionary *row in on)
            for (NSDictionary *tool in server_of(row).tools) {
                if (tools.count == 100) break;
                NSString *about = [tool[@"description"] isKindOfClass:NSString.class] ? tool[@"description"] : @"";
                NSDictionary *schema = [tool[@"inputSchema"] isKindOfClass:NSDictionary.class] ? tool[@"inputSchema"]
                                                                                              : @{ @"type": @"object" };
                [tools addObject:@{ @"name": wire_name(tool[@"name"], taken), @"tool": tool[@"name"], @"schema": schema,
                                    @"description": about.length > 2000 ? [about substringToIndex:2000] : about,
                                    @"server": row[@"id"], @"label": row[@"name"] ?: @"MCP" }];
            }
        done(tools);
    };
    dispatch_group_notify(all, dispatch_get_main_queue(), tell);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC), dispatch_get_main_queue(), tell);
}

static void call_tool(McpServer *server, NSDictionary *tool, NSDictionary *arguments, BOOL again, LunaTold done) {
    request(server, @"tools/call", @{ @"name": tool[@"tool"], @"arguments": arguments ?: @{} }, NO,
            ^(NSDictionary *result, NSString *kind, NSString *text) {
        if (!result) {
            /* The session has ended on the server. */
            if (again && [kind isEqualToString:@"address"]) {
                open_server(server, ^(NSDictionary *opened, NSString *no, NSString *words) {
                    if (opened) call_tool(server, tool, arguments, NO, done);
                    else done([NSString stringWithFormat:@"The server failed (%@): %@", no, words], YES);
                });
                return;
            }
            done([NSString stringWithFormat:@"The server failed (%@): %@", kind, text], YES);
            return;
        }
        NSMutableArray *parts = [NSMutableArray array];
        for (NSDictionary *part in [result[@"content"] isKindOfClass:NSArray.class] ? result[@"content"] : @[]) {
            if (![part isKindOfClass:NSDictionary.class]) continue;
            NSDictionary *resource = [part[@"resource"] isKindOfClass:NSDictionary.class] ? part[@"resource"] : nil;
            id words = part[@"text"] ?: resource[@"text"] ?: part[@"uri"];
            [parts addObject:[words isKindOfClass:NSString.class] ? words
                : [NSString stringWithFormat:@"[%@ that cannot be shown]", part[@"type"] ?: @"content"]];
        }
        if (!parts.count && result[@"structuredContent"]) {
            NSData *data = [NSJSONSerialization dataWithJSONObject:@[ result[@"structuredContent"] ] options:0 error:nil];
            [parts addObject:[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] ?: @""];
        }
        done([parts componentsJoinedByString:@"\n\n"], [result[@"isError"] isEqual:@YES]);
    });
}

void luna_tool_run(NSDictionary *tool, NSDictionary *arguments, LunaTold done) {
    for (NSDictionary *row in luna_list(@"servers"))
        if ([row[@"id"] isEqual:tool[@"server"]]) {
            call_tool(server_of(row), tool, arguments, YES, done);
            return;
        }
    done(@"This server is gone.", YES);
}

/* ---- a page of the web, as text */

static NSString *replaced(NSString *text, NSString *pattern, NSString *with) {
    NSRegularExpression *find = [NSRegularExpression regularExpressionWithPattern:pattern
        options:NSRegularExpressionCaseInsensitive | NSRegularExpressionDotMatchesLineSeparators error:nil];
    return [find stringByReplacingMatchesInString:text options:0 range:NSMakeRange(0, text.length) withTemplate:with];
}

static NSString *text_of(NSString *html) {
    NSString *text = replaced(html, @"<(script|style|noscript|svg|head|nav|footer)\\b.*?</\\1>", @" ");
    text = replaced(text, @"<!--.*?-->", @" ");
    text = replaced(text, @"<(br|/p|/div|/li|/h[1-6]|/tr)\\b[^>]*>", @"\n");
    text = replaced(text, @"<[^>]+>", @" ");
    NSDictionary *names = @{ @"&nbsp;": @" ", @"&lt;": @"<", @"&gt;": @">", @"&quot;": @"\"", @"&#39;": @"'", @"&amp;": @"&" };
    for (NSString *name in @[ @"&nbsp;", @"&lt;", @"&gt;", @"&quot;", @"&#39;", @"&amp;" ])
        text = [text stringByReplacingOccurrencesOfString:name withString:names[name]];
    text = replaced(text, @"[ \\t\\r]+", @" ");
    return [replaced(text, @"\\n\\s*\\n+", @"\n") stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
}

void luna_page(NSString *address, LunaTold done) {
    NSURL *url = luna_safe_url(address);
    /* Only the open web: a model does not reach the home network. */
    if (!url || ![url.scheme.lowercaseString isEqualToString:@"https"]) {
        done(@"Only https addresses of the web can be read.", YES);
        return;
    }
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url];
    request.timeoutInterval = 20;
    NSURLSession *session = [NSURLSession sessionWithConfiguration:NSURLSessionConfiguration.ephemeralSessionConfiguration];
    [[session dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
        const NSInteger status = [response isKindOfClass:NSHTTPURLResponse.class] ? ((NSHTTPURLResponse *)response).statusCode : 0;
        if (error || status != 200) {
            done([NSString stringWithFormat:@"The page did not open (%ld). %@", (long)status, error.localizedDescription ?: @""], YES);
            return;
        }
        if (data.length > 4 << 20) data = [data subdataWithRange:NSMakeRange(0, 4 << 20)];
        NSString *text = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding]
            ?: [[NSString alloc] initWithData:data encoding:NSISOLatin1StringEncoding] ?: @"";
        if ([response.MIMEType containsString:@"html"]) text = text_of(text);
        else if (![response.MIMEType hasPrefix:@"text/"] && ![response.MIMEType containsString:@"json"]) text = @"This is not a page of text.";
        done(text, NO);
    }] resume];
    [session finishTasksAndInvalidate];
}

// Public, approved queries only. Ephemeral requests send no provider or MCP credentials.
@interface LunaResults : NSObject <NSXMLParserDelegate>
@property(nonatomic, strong) NSMutableArray *cards;
@property(nonatomic, strong) NSMutableDictionary *item;
@property(nonatomic, strong) NSMutableString *field;
@end

@implementation LunaResults
- (void)parser:(NSXMLParser *)p didStartElement:(NSString *)name namespaceURI:(NSString *)ns
 qualifiedName:(NSString *)q attributes:(NSDictionary *)attrs {
    if ([name isEqual:@"item"]) self.item = [NSMutableDictionary dictionary];
    self.field = [NSMutableString string];
}
- (void)parser:(NSXMLParser *)p foundCharacters:(NSString *)s {
    if (self.field.length < 2048) [self.field appendString:s];
}
- (void)parser:(NSXMLParser *)p foundCDATA:(NSData *)data {
    [self parser:p foundCharacters:[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] ?: @""];
}
- (void)parser:(NSXMLParser *)p didEndElement:(NSString *)name namespaceURI:(NSString *)ns qualifiedName:(NSString *)q {
    if (!self.item) return;
    if ([name isEqual:@"item"]) {
        NSString *link = self.item[@"link"];
        if ([link hasPrefix:@"https://"] && link.length < 700 && luna_safe_url(link) && [self.item[@"title"] length]) {
            [self.cards addObject:self.item];
        }
        self.item = nil;
        if (self.cards.count == 4) [p abortParsing];
    } else if ([@[@"title",@"link",@"description"] containsObject:name]) {
        NSString *value = text_of(self.field);
        NSUInteger limit = [name isEqual:@"description"] ? 320 : [name isEqual:@"title"] ? 130 : value.length;
        self.item[name] = value.length > limit ? [value substringWithRange:[value rangeOfComposedCharacterSequencesForRange:NSMakeRange(0,limit)]] : value;
    }
}
@end

void luna_search(NSString *terms, LunaTold done) {
    if (!terms.length || terms.length > 300) { done(@"Invalid search query.", YES); return; }
    NSURLComponents *where = [NSURLComponents componentsWithString:@"https://www.bing.com/search"];
    where.queryItems = @[[NSURLQueryItem queryItemWithName:@"format" value:@"rss"],
                         [NSURLQueryItem queryItemWithName:@"q" value:terms]];
    NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    config.timeoutIntervalForResource = 12;
    NSURLSession *session = [NSURLSession sessionWithConfiguration:config];
    [[session dataTaskWithURL:where.URL completionHandler:^(NSData *data, NSURLResponse *r, NSError *e) {
        if (e || ![r isKindOfClass:NSHTTPURLResponse.class] || [(NSHTTPURLResponse *)r statusCode] != 200 || data.length > 1000000) {
            done(@"Search unavailable. Do not claim to have verified this.", YES); return;
        }
        NSXMLParser *parser = [[NSXMLParser alloc] initWithData:data];
        parser.shouldResolveExternalEntities = NO;
        LunaResults *results = [LunaResults new];
        results.cards = [NSMutableArray array];
        parser.delegate = results;
        [parser parse];
        NSData *json = [NSJSONSerialization dataWithJSONObject:results.cards options:0 error:nil];
        if (!results.cards.count || !json) { done(@"No web results. Do not invent citations.", YES); return; }
        done([[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding], NO);
    }] resume];
    [session finishTasksAndInvalidate];
}

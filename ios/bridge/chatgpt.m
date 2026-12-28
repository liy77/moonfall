/* The person's ChatGPT plan: the same sign in as the desktop app (host/providers.mika), OAuth
 * with PKCE. The page opens inside the app and comes back to a port that only this phone can
 * reach. The tokens stay in the Keychain. */
#import <CommonCrypto/CommonDigest.h>
#import <SafariServices/SafariServices.h>
#import <Security/Security.h>
#include <arpa/inet.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
#include "inside.h"

static NSString *const authorize_page = @"https://auth.openai.com/api/accounts/authorize";
static NSString *const token_page = @"https://auth.openai.com/api/accounts/oauth/token";
static NSString *const revoke_page = @"https://auth.openai.com/api/accounts/oauth/revoke";
static NSString *const resource = @"https://api.openai.com/v1";
static NSString *const scope = @"openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
static NSString *const first_client = @"dynamic_agent_client"; /* until the server gives this phone its own */
static NSString *const callback = @"/auth/callback";

static NSString *base64url(NSData *data) {
    NSString *text = [data base64EncodedStringWithOptions:0];
    text = [text stringByReplacingOccurrencesOfString:@"+" withString:@"-"];
    text = [text stringByReplacingOccurrencesOfString:@"/" withString:@"_"];
    return [text stringByReplacingOccurrencesOfString:@"=" withString:@""];
}

/* Nil when the system has no random bytes to give. */
static NSString *secret(void) {
    uint8_t bytes[32];
    if (SecRandomCopyBytes(kSecRandomDefault, sizeof bytes, bytes) != errSecSuccess) return nil;
    return base64url([NSData dataWithBytes:bytes length:sizeof bytes]);
}

static NSString *form(NSArray<NSArray<NSString *> *> *fields) {
    NSCharacterSet *plain = [NSCharacterSet characterSetWithCharactersInString:
        @"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~"];
    NSMutableArray *parts = [NSMutableArray array];
    for (NSArray<NSString *> *field in fields)
        [parts addObject:[NSString stringWithFormat:@"%@=%@", field[0],
                          [field[1] stringByAddingPercentEncodingWithAllowedCharacters:plain]]];
    return [parts componentsJoinedByString:@"&"];
}

static void post_form(NSString *page, NSArray *fields, void (^done)(NSInteger status, NSDictionary *json)) {
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:[NSURL URLWithString:page]];
    request.HTTPMethod = @"POST";
    request.timeoutInterval = 30;
    request.HTTPBody = [form(fields) dataUsingEncoding:NSUTF8StringEncoding];
    [request setValue:@"application/x-www-form-urlencoded" forHTTPHeaderField:@"Content-Type"];
    [request setValue:@"application/json" forHTTPHeaderField:@"Accept"];
    NSURLSession *session = [NSURLSession sessionWithConfiguration:NSURLSessionConfiguration.ephemeralSessionConfiguration];
    [[session dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
        [session finishTasksAndInvalidate];
        id json = data.length ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
        const NSInteger status = error || ![response isKindOfClass:NSHTTPURLResponse.class] ? 0
            : ((NSHTTPURLResponse *)response).statusCode;
        done(status, [json isKindOfClass:NSDictionary.class] ? json : @{});
    }] resume];
}

static NSString *text_in(NSDictionary *json, NSString *name) {
    NSString *text = json[name];
    return [text isKindOfClass:NSString.class] ? text : @"";
}

/* The address inside an id token, only to show which account it is. */
static NSString *email_in(NSString *token) {
    NSArray<NSString *> *parts = [token componentsSeparatedByString:@"."];
    if (parts.count < 2) return @"";
    NSString *body = [[parts[1] stringByReplacingOccurrencesOfString:@"-" withString:@"+"]
        stringByReplacingOccurrencesOfString:@"_" withString:@"/"];
    while (body.length % 4) body = [body stringByAppendingString:@"="];
    NSData *data = [[NSData alloc] initWithBase64EncodedString:body options:0];
    id json = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
    return [json isKindOfClass:NSDictionary.class] ? text_in(json, @"email") : @"";
}

static BOOL same(NSString *a, NSString *b) {
    NSData *x = [a dataUsingEncoding:NSUTF8StringEncoding], *y = [b dataUsingEncoding:NSUTF8StringEncoding];
    if (x.length != y.length) return NO;
    const uint8_t *p = x.bytes, *q = y.bytes;
    uint8_t different = 0;
    for (NSUInteger i = 0; i < x.length; ++i) different |= p[i] ^ q[i];
    return !different;
}

@interface SignIn : NSObject <SFSafariViewControllerDelegate>
@end

static SignIn *signing; /* main thread */

@implementation SignIn {
    dispatch_source_t _door;
    NSString *_state, *_verifier, *_return, *_client;
    SFSafariViewController *_page;
}

- (BOOL)begin {
    UIViewController *from = luna_top();
    _state = secret(), _verifier = secret();
    NSString *nonce = secret();
    const int door = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in address = { .sin_len = sizeof address, .sin_family = AF_INET };
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    socklen_t length = sizeof address;
    if (!from || !_state || !_verifier || !nonce || door < 0 || bind(door, (struct sockaddr *)&address, length) ||
        listen(door, 4) || getsockname(door, (struct sockaddr *)&address, &length)) {
        if (door >= 0) close(door);
        return NO;
    }
    fcntl(door, F_SETFL, O_NONBLOCK);
    _return = [NSString stringWithFormat:@"http://127.0.0.1:%d%@", ntohs(address.sin_port), callback];
    _door = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, (uintptr_t)door, 0, dispatch_get_main_queue());
    __weak SignIn *me = self;
    dispatch_source_set_event_handler(_door, ^{ [me visitor:accept(door, NULL, NULL)]; });
    dispatch_source_set_cancel_handler(_door, ^{ close(door); });
    dispatch_resume(_door);

    NSString *host = luna_secret(@"chatgpt.host");
    if (!host.length) {
        host = [@"urn:uuid:" stringByAppendingString:NSUUID.UUID.UUIDString.lowercaseString];
        luna_keep_secret(@"chatgpt.host", host);
    }
    _client = luna_secret(@"chatgpt.client");
    NSData *verifier = [_verifier dataUsingEncoding:NSASCIIStringEncoding];
    uint8_t digest[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(verifier.bytes, (CC_LONG)verifier.length, digest);
    NSMutableArray *fields = [@[
        @[ @"client_id", _client.length ? _client : first_client ], @[ @"ext_agent_host_id", host ],
        @[ @"response_type", @"code" ], @[ @"redirect_uri", _return ], @[ @"scope", scope ],
        @[ @"resource", resource ], @[ @"state", _state ], @[ @"nonce", nonce ],
        @[ @"code_challenge_method", @"S256" ],
        @[ @"code_challenge", base64url([NSData dataWithBytes:digest length:sizeof digest]) ] ] mutableCopy];
    if (!_client.length) [fields addObject:@[ @"agent_name_hint", @"MoonFall" ]];
    _page = [[SFSafariViewController alloc]
        initWithURL:[NSURL URLWithString:[NSString stringWithFormat:@"%@?%@", authorize_page, form(fields)]]];
    _page.delegate = self;
    [from presentViewController:_page animated:YES completion:nil];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 300 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ [me end:@"late"]; });
    return YES;
}

/* Main thread. Only the first end counts. "" is a person who gave up. */
- (void)end:(NSString *)how {
    if (signing != self) return;
    signing = nil;
    if (_door) dispatch_source_cancel(_door);
    [_page dismissViewControllerAnimated:YES completion:nil];
    luna_post(LUNA_SIGNED, how);
}

- (void)safariViewControllerDidFinish:(SFSafariViewController *)controller {
    (void)controller;
    [self end:@""];
}

- (void)visitor:(int)socket {
    if (socket < 0) return;
    /* A browser may open a connection and say nothing. */
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        const struct timeval wait = { .tv_sec = 5 };
        const int yes = 1;
        fcntl(socket, F_SETFL, 0);
        setsockopt(socket, SOL_SOCKET, SO_RCVTIMEO, &wait, sizeof wait);
        setsockopt(socket, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof yes);
        char bytes[8192];
        const ssize_t count = recv(socket, bytes, sizeof bytes, 0);
        NSString *head = count > 0 ? [[NSString alloc] initWithBytes:bytes length:(NSUInteger)count
                                                            encoding:NSISOLatin1StringEncoding] : @"";
        NSArray<NSString *> *words = [[head componentsSeparatedByString:@"\r\n"].firstObject componentsSeparatedByString:@" "];
        NSURLComponents *target = words.count > 1 && [words[0] isEqualToString:@"GET"]
            ? [NSURLComponents componentsWithString:words[1]] : nil;
        NSMutableDictionary *query = [NSMutableDictionary dictionary];
        for (NSURLQueryItem *item in target.queryItems)
            query[item.name] = [item.value stringByReplacingOccurrencesOfString:@"+" withString:@" "] ?: @"";
        const BOOL ours = [target.path isEqualToString:callback] && same(query[@"state"] ?: @"", self->_state);
        NSString *said = !ours ? @"MoonFall" : luna_language() ? @"All done. You can go back to MoonFall."
                                                               : @"Tudo certo. Pode voltar ao MoonFall.";
        NSString *page = [NSString stringWithFormat:@"<!doctype html><meta charset=\"utf-8\">"
            "<meta name=\"viewport\" content=\"width=device-width\"><title>MoonFall</title>"
            "<p style=\"font:17px -apple-system;margin:30vh 24px;text-align:center\">%@</p>", said];
        NSData *body = [page dataUsingEncoding:NSUTF8StringEncoding];
        NSMutableData *reply = [[[NSString stringWithFormat:@"HTTP/1.1 %@\r\nContent-Type: text/html; charset=utf-8\r\n"
            "Content-Length: %lu\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
            ours ? @"200 OK" : @"404 Not Found", (unsigned long)body.length] dataUsingEncoding:NSUTF8StringEncoding] mutableCopy];
        [reply appendData:body];
        send(socket, reply.bytes, reply.length, 0);
        close(socket);
        if (ours) dispatch_async(dispatch_get_main_queue(), ^{ [self returned:query]; });
    });
}

- (void)returned:(NSDictionary<NSString *, NSString *> *)query {
    if (signing != self) return;
    if (query[@"error"]) {
        [self end:[query[@"error"] isEqualToString:@"access_denied"] ? @"denied" : @"failed"];
        return;
    }
    NSString *client = _client.length ? _client : query[@"client_id"];
    if (![query[@"code"] length] || !client.length || [client isEqualToString:first_client]) {
        [self end:@"failed"];
        return;
    }
    dispatch_source_cancel(_door);
    post_form(token_page, @[
        @[ @"grant_type", @"authorization_code" ], @[ @"client_id", client ], @[ @"code", query[@"code"] ],
        @[ @"code_verifier", _verifier ], @[ @"redirect_uri", _return ], @[ @"resource", resource ]
    ], ^(NSInteger status, NSDictionary *json) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (signing != self) return; /* the person closed the page */
            NSString *access = text_in(json, @"access_token");
            if (status != 200 || !access.length || !luna_keep_secret(@"chatgpt", access)) {
                [self end:status ? @"failed" : @"network"];
                return;
            }
            luna_keep_secret(@"chatgpt.client", client);
            luna_keep_secret(@"chatgpt.refresh", text_in(json, @"refresh_token"));
            luna_set_text("chatgpt.email", email_in(text_in(json, @"id_token")).UTF8String);
            [self end:@"done"];
        });
    });
}
@end

void luna_sign_in(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (signing) return;
        SignIn *next = [[SignIn alloc] init];
        signing = next;
        if (![next begin]) [next end:@"failed"];
    });
}

void luna_sign_out(void) {
    @autoreleasepool {
        NSString *refresh = luna_secret(@"chatgpt.refresh"), *client = luna_secret(@"chatgpt.client");
        luna_keep_secret(@"chatgpt", @"");
        luna_keep_secret(@"chatgpt.refresh", @"");
        luna_set_text("chatgpt.email", "");
        if (refresh.length && client.length)
            post_form(revoke_page, @[ @[ @"token", refresh ], @[ @"token_type_hint", @"refresh_token" ],
                                      @[ @"client_id", client ] ], ^(NSInteger status, NSDictionary *json) { (void)status, (void)json; });
    }
}

void luna_chatgpt_refresh(void (^done)(BOOL)) {
    NSString *refresh = luna_secret(@"chatgpt.refresh"), *client = luna_secret(@"chatgpt.client");
    if (!refresh.length) {
        done(NO);
        return;
    }
    post_form(token_page, @[ @[ @"grant_type", @"refresh_token" ], @[ @"client_id", client.length ? client : first_client ],
                             @[ @"refresh_token", refresh ], @[ @"resource", resource ] ],
              ^(NSInteger status, NSDictionary *json) {
        NSString *access = text_in(json, @"access_token"), *next = text_in(json, @"refresh_token");
        if (status == 200 && access.length) {
            if (next.length) luna_keep_secret(@"chatgpt.refresh", next);
            done(luna_keep_secret(@"chatgpt", access));
            return;
        }
        /* The session is over: the person signs in again. */
        if (status == 400 || status == 401) {
            luna_keep_secret(@"chatgpt", @"");
            luna_keep_secret(@"chatgpt.refresh", @"");
        }
        done(NO);
    });
}

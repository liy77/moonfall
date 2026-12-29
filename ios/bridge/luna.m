/* The iPhone behind luna.h. Nothing here decides what to do: app.mika does. Speech, photos
 * and text are recognized on the phone, except that iOS sends the voice to Apple when the
 * language has no recognizer on the device. */
#import <AVFoundation/AVFoundation.h>
#import <Contacts/Contacts.h>
#import <EventKit/EventKit.h>
#import <MessageUI/MessageUI.h>
#import <Photos/Photos.h>
#import <Speech/Speech.h>
#import <UIKit/UIKit.h>
#import <UserNotifications/UserNotifications.h>
#import <Vision/Vision.h>
#include <uikit/native_app.h>
#include "inside.h"

extern int mikasa_run(void);

typedef NSArray<NSArray<NSString *> *> Lines;

static void post(int32_t code, NSString *text) { UINativeApp_Post(code, text.UTF8String ?: ""); }
static void onMain(dispatch_block_t work) { dispatch_async(dispatch_get_main_queue(), work); }
static NSString *string(const char *text) { return [NSString stringWithUTF8String:text ?: ""] ?: @""; }
// Legacy "pt" remains the Brazilian Portuguese preference.
static NSString *interfaceCode(void) {
    NSString *code = [NSUserDefaults.standardUserDefaults stringForKey:@"luna.language"];
    if (!code.length) code = NSLocale.preferredLanguages.firstObject ?: @"en";
    if ([code hasPrefix:@"pt-PT"]) return @"pt-PT";
    if ([code hasPrefix:@"pt"]) return @"pt-BR";
    if ([code hasPrefix:@"zh"]) return @"zh-CN";
    for (NSString *lang in @[@"de",@"ja",@"ru",@"fr"])
        if ([code hasPrefix:lang]) return lang;
    return @"en";
}

static NSString *voiceLocale(void) {
    NSString *code = interfaceCode();
    NSDictionary *locales = @{@"en":@"en-US",@"de":@"de-DE",@"ru":@"ru-RU",@"fr":@"fr-FR",@"ja":@"ja-JP"};
    return locales[code] ?: code;
}

static BOOL english(void) { return ![interfaceCode() hasPrefix:@"pt"]; }

const char *luna_locale(void) {
    @autoreleasepool { return luna_lend(interfaceCode()); }
}

const char *luna_translate(const char *source, const char *fallback) {
    @autoreleasepool {
        static NSString *last;
        static NSDictionary *entries;
        NSString *code = interfaceCode();
        if (![last isEqualToString:code]) {
            NSURL *url = [NSBundle.mainBundle URLForResource:code withExtension:@"json" subdirectory:@"i18n"];
            NSData *data = url ? [NSData dataWithContentsOfURL:url] : nil;
            NSDictionary *sections = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
            NSMutableDictionary *all = [NSMutableDictionary dictionary];
            for (NSDictionary *section in sections.allValues) [all addEntriesFromDictionary:section];
            entries = all;
            last = code;
        }
        return luna_lend(entries[string(source)] ?: string([code hasPrefix:@"pt"] ? source : fallback));
    }
}

static NSString *fold(NSString *text) {
    return [text stringByFoldingWithOptions:NSCaseInsensitiveSearch | NSDiacriticInsensitiveSearch |
                                            NSWidthInsensitiveSearch
                                     locale:[NSLocale localeWithLocaleIdentifier:@"en_US"]];
}

static NSCalendar *calendar(void) {
    return [NSCalendar calendarWithIdentifier:NSCalendarIdentifierGregorian];
}

static NSDateComponents *components(int32_t date, int32_t minute) {
    NSDateComponents *parts = [[NSDateComponents alloc] init];
    parts.year = date / 10000;
    parts.month = date / 100 % 100;
    parts.day = date % 100;
    if (minute >= 0) {
        parts.hour = minute / 60;
        parts.minute = minute % 60;
    }
    return parts;
}

static UIViewController *top(void) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:UIWindowScene.class]) continue;
        UIViewController *controller = ((UIWindowScene *)scene).windows.firstObject.rootViewController;
        while (controller.presentedViewController) controller = controller.presentedViewController;
        if (controller) return controller;
    }
    return nil;
}

/* ---- the lines of the last search */

static Lines *found;
static NSObject *foundLock;

static void deliver(Lines *lines, int32_t code) {
    @synchronized(foundLock) { found = lines; }
    post(code, @"");
}

void luna_post(int32_t code, NSString *text) { post(code, text ?: @""); }
NSString *luna_string(const char *text) { return string(text); }
UIViewController *luna_top(void) { return top(); }
void luna_keep(Lines *lines) {
    @synchronized(foundLock) { found = lines; }
}

int32_t luna_count(void) {
    @synchronized(foundLock) { return (int32_t)found.count; }
}

/* Read by the program's thread alone, which copies the text before the next call. */
static const char *lend(NSString *text) {
    static NSData *lent;
    NSMutableData *data = [[text dataUsingEncoding:NSUTF8StringEncoding] mutableCopy] ?: [NSMutableData data];
    [data appendBytes:"" length:1];
    lent = data;
    return lent.bytes;
}

const char *luna_lend(NSString *text) { return lend(text); }

const char *luna_line(int32_t index, int32_t part) {
    @autoreleasepool {
        @synchronized(foundLock) {
            if (index < 0 || index >= (int32_t)found.count || part < 0 || part >= (int32_t)found[index].count) return "";
            return lend(found[index][part]);
        }
    }
}

const char *luna_asset(const char *name) {
    @autoreleasepool {
        return lend([NSBundle.mainBundle.bundlePath stringByAppendingPathComponent:string(name)]);
    }
}

int32_t luna_language(void) {
    @autoreleasepool { return english(); }
}

int32_t luna_date(void) {
    @autoreleasepool {
        NSDateComponents *now = [calendar() components:NSCalendarUnitYear | NSCalendarUnitMonth | NSCalendarUnitDay
                                              fromDate:NSDate.date];
        return (int32_t)(now.year * 10000 + now.month * 100 + now.day);
    }
}

int32_t luna_minute(void) {
    @autoreleasepool {
        NSDateComponents *now = [calendar() components:NSCalendarUnitHour | NSCalendarUnitMinute fromDate:NSDate.date];
        return (int32_t)(now.hour * 60 + now.minute);
    }
}

/* ---- listening and speaking, on the main queue */

@interface Voice : NSObject <AVSpeechSynthesizerDelegate>
- (void)listen;
- (void)stopListening;
- (void)say:(NSString *)text after:(BOOL)after;
- (void)hush;
- (void)stayOn:(BOOL)on;
@end

/* What follows "Ei Luna", or nil when nobody called. */
static NSString *called(NSString *text) {
    static NSRegularExpression *name;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        name = [NSRegularExpression regularExpressionWithPattern:@"\\b(ei|hei|hey|ey|oi|ola|ok|okay|e ai)[ ,.!]+luna\\b[ ,.!?]*"
                                                         options:NSRegularExpressionCaseInsensitive error:nil];
    });
    /* As long as the text itself, so that the place in one is the place in the other. */
    NSString *folded = [text stringByFoldingWithOptions:NSDiacriticInsensitiveSearch locale:nil];
    if (folded.length != text.length) text = folded;
    NSTextCheckingResult *last = [name matchesInString:folded options:0 range:NSMakeRange(0, folded.length)].lastObject;
    return last ? [text substringFromIndex:NSMaxRange(last.range)] : nil;
}

/* One engine for both kinds of listening. While Luna stays on it never stops, because iOS lets an
 * app go on with the microphone in the background but not start it there. */
@implementation Voice {
    AVAudioEngine *_engine;
    SFSpeechAudioBufferRecognitionRequest *_request; /* read by the audio thread under @synchronized */
    SFSpeechRecognitionTask *_task;
    NSTimer *_silence, *_renewal;
    NSString *_heard;
    NSDate *_heardAt;
    NSUInteger _turn; /* answers for an older one are ignored */
    BOOL _always, _waiting; /* for the name, not for a sentence */
    BOOL _named;            /* the sentence began with the name */
    AVSpeechSynthesizer *_synthesizer;
    AVSpeechUtterance *_utterance;
}

- (instancetype)init {
    if (!(self = [super init])) return nil;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(interrupted:) name:AVAudioSessionInterruptionNotification object:nil];
    [center addObserver:self selector:@selector(rebuilt:) name:AVAudioSessionMediaServicesWereResetNotification object:nil];
    [center addObserver:self selector:@selector(rebuilt:) name:AVAudioEngineConfigurationChangeNotification object:nil];
    [center addObserver:self selector:@selector(rebuilt:) name:UIApplicationDidBecomeActiveNotification object:nil];
    return self;
}

/* A call, or another app that wants the microphone alone. */
- (void)interrupted:(NSNotification *)note {
    const BOOL began = [note.userInfo[AVAudioSessionInterruptionTypeKey] unsignedIntegerValue] == AVAudioSessionInterruptionTypeBegan;
    onMain(^{
        const BOOL sentence = self->_request && !self->_waiting;
        [self end];
        [self closeEngine];
        if (began && sentence) post(LUNA_SILENCE, @"");
        if (!began) [self settle];
    });
}

- (void)rebuilt:(NSNotification *)note {
    const BOOL active = [note.name isEqualToString:UIApplicationDidBecomeActiveNotification];
    onMain(^{
        if (self->_engine.isRunning || (active && !self->_always)) return;
        const BOOL sentence = self->_request && !self->_waiting;
        [self end];
        [self closeEngine];
        if (sentence) post(LUNA_SILENCE, @"");
        [self settle];
    });
}

- (void)allowed:(dispatch_block_t)then {
    const NSUInteger turn = ++_turn;
    [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus status) {
        onMain(^{
            if (turn != self->_turn) return;
            if (status != SFSpeechRecognizerAuthorizationStatusAuthorized) {
                post(LUNA_FAILED, @"speech");
                return;
            }
            [AVAudioSession.sharedInstance requestRecordPermission:^(BOOL granted) {
                onMain(^{
                    if (turn != self->_turn) return;
                    if (granted) then();
                    else post(LUNA_FAILED, @"microphone");
                });
            }];
        });
    }];
}

- (void)listen {
    [self hush];
    [self allowed:^{
        if (![self recognize:NO]) post(LUNA_FAILED, @"listen");
    }];
}

- (void)stayOn:(BOOL)on {
    if (on == _always) return;
    _always = on;
    if (!on) {
        if (_waiting) [self end];
        if (!_request && !_utterance) [self closeEngine];
        return;
    }
    if (_request || _utterance) return;
    [self allowed:^{ [self settle]; }];
}

/* Back to waiting for the name, once nothing else is going on. */
- (void)settle {
    if (!_always || _request || _utterance) {
        if (!_always && !_request && !_utterance) [self closeEngine];
        return;
    }
    const NSUInteger turn = ++_turn;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 400 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        if (turn != self->_turn || !self->_always || self->_request || self->_utterance) return;
        if ([self recognize:YES]) return;
        /* Another app has the microphone: ask again later. */
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
            if (turn == self->_turn) [self settle];
        });
    });
}

- (SFSpeechRecognizer *)recognizer {
    return [[SFSpeechRecognizer alloc] initWithLocale:[NSLocale localeWithLocaleIdentifier:voiceLocale()]];
}

- (BOOL)openEngine {
    if (_engine.isRunning) return YES;
    [self closeEngine];
    AVAudioSession *session = AVAudioSession.sharedInstance;
    /* Music goes on while she only waits for her name. */
    const AVAudioSessionCategoryOptions options = AVAudioSessionCategoryOptionDefaultToSpeaker | AVAudioSessionCategoryOptionAllowBluetoothHFP |
        (_always ? AVAudioSessionCategoryOptionMixWithOthers : AVAudioSessionCategoryOptionDuckOthers);
    if (![session setCategory:AVAudioSessionCategoryPlayAndRecord mode:AVAudioSessionModeDefault options:options error:nil] ||
        ![session setActive:YES error:nil]) return NO;
    AVAudioEngine *engine = [[AVAudioEngine alloc] init];
    AVAudioFormat *format = [engine.inputNode outputFormatForBus:0];
    if (format.sampleRate <= 0 || format.channelCount == 0) return NO;
    [engine.inputNode installTapOnBus:0 bufferSize:1024 format:format block:^(AVAudioPCMBuffer *buffer, AVAudioTime *time) {
        (void)time;
        SFSpeechAudioBufferRecognitionRequest *request;
        @synchronized(self) { request = self->_request; }
        [request appendAudioPCMBuffer:buffer];
    }];
    [engine prepare];
    if (![engine startAndReturnError:nil]) {
        [engine.inputNode removeTapOnBus:0];
        return NO;
    }
    _engine = engine;
    return YES;
}

- (void)closeEngine {
    if (!_engine) return;
    [_engine.inputNode removeTapOnBus:0];
    [_engine stop];
    _engine = nil;
}

- (BOOL)recognize:(BOOL)waiting {
    SFSpeechRecognizer *recognizer = [self recognizer];
    if (!recognizer.available) return NO;
    /* What is said all day long never leaves the phone. */
    if (waiting && !recognizer.supportsOnDeviceRecognition) {
        _always = NO;
        post(LUNA_FAILED, @"wake");
        return YES;
    }
    if (![self openEngine]) return NO;
    SFSpeechAudioBufferRecognitionRequest *request = [[SFSpeechAudioBufferRecognitionRequest alloc] init];
    request.shouldReportPartialResults = YES;
    request.requiresOnDeviceRecognition = recognizer.supportsOnDeviceRecognition;
    if (waiting) request.contextualStrings = @[ @"Ei Luna", @"Hey Luna", @"Oi Luna", @"Luna" ];
    const NSUInteger turn = ++_turn;
    _heard = @"";
    _heardAt = NSDate.date;
    _waiting = waiting;
    _named = NO;
    @synchronized(self) { _request = request; }
    if (waiting) _renewal = [NSTimer scheduledTimerWithTimeInterval:50 target:self selector:@selector(renew) userInfo:nil repeats:YES];
    else [self wait:7];
    _task = [recognizer recognitionTaskWithRequest:request resultHandler:^(SFSpeechRecognitionResult *result, NSError *error) {
        onMain(^{
            if (turn != self->_turn) return;
            [self hears:result.bestTranscription.formattedString ?: @""];
            if (turn != self->_turn || (!error && !result.final)) return;
            if (!self->_waiting) {
                [self finish];
                return;
            }
            [self end];
            [self settle];
        });
    }];
    return YES;
}

/* A recognition gets slower the longer it lasts. Not while someone speaks. */
- (void)renew {
    if (!_waiting || -_heardAt.timeIntervalSinceNow < 3) return;
    [self end];
    [self settle];
}

- (void)hears:(NSString *)text {
    if (!text.length || [text isEqualToString:_heard]) return;
    _heard = text;
    _heardAt = NSDate.date;
    if (_waiting) {
        if (!called(text)) return;
        _waiting = NO;
        _named = YES;
        [_renewal invalidate];
        _renewal = nil;
        [[[UINotificationFeedbackGenerator alloc] init] notificationOccurred:UINotificationFeedbackTypeSuccess];
        post(LUNA_WAKE, @"here");
        [self wait:6];
    }
    NSString *sentence = [self sentence];
    if (!sentence.length) return;
    post(LUNA_HEARING, sentence);
    [self wait:1.4];
}

- (NSString *)sentence { return _named ? called(_heard) ?: @"" : _heard; }

- (void)wait:(NSTimeInterval)seconds {
    [_silence invalidate];
    _silence = [NSTimer scheduledTimerWithTimeInterval:seconds target:self selector:@selector(finish) userInfo:nil repeats:NO];
}

- (void)finish {
    if (!_request || _waiting) return;
    NSString *text = [self sentence];
    [self end];
    post(text.length ? LUNA_HEARD : LUNA_SILENCE, text);
    [self settle];
}

/* Nothing that is still on its way is delivered. The engine goes on while Luna stays on. */
- (void)end {
    ++_turn;
    [_silence invalidate];
    [_renewal invalidate];
    _silence = _renewal = nil;
    SFSpeechAudioBufferRecognitionRequest *request;
    @synchronized(self) {
        request = _request;
        _request = nil;
    }
    [request endAudio];
    [_task cancel];
    _task = nil;
    _waiting = NO;
    if (!_always) [self closeEngine];
}

- (void)stopListening {
    if (_request && !_waiting) {
        [self finish];
    } else {
        if (!_waiting) ++_turn;
        post(LUNA_SILENCE, @"");
    }
}

- (AVSpeechSynthesisVoice *)voice {
    NSString *language = voiceLocale();
    NSString *chosen = [NSUserDefaults.standardUserDefaults stringForKey:@"luna.voice"];
    AVSpeechSynthesisVoice *own = chosen.length ? [AVSpeechSynthesisVoice voiceWithIdentifier:chosen] : nil;
    if ([own.language isEqualToString:language]) return own;
    AVSpeechSynthesisVoice *best = [AVSpeechSynthesisVoice voiceWithLanguage:language];
    for (AVSpeechSynthesisVoice *voice in AVSpeechSynthesisVoice.speechVoices)
        if ([voice.language isEqualToString:language] && voice.quality > best.quality) best = voice;
    return best;
}

- (void)say:(NSString *)text after:(BOOL)after {
    if (!after) [self hush];
    if (!text.length) {
        if (!_utterance) post(LUNA_SPOKEN, @"");
        return;
    }
    /* She does not answer to her own voice. */
    if (_request) [self end];
    ++_turn;
    if (!_always) {
        AVAudioSession *session = AVAudioSession.sharedInstance;
        [session setCategory:AVAudioSessionCategoryPlayback mode:AVAudioSessionModeSpokenAudio
                     options:AVAudioSessionCategoryOptionDuckOthers error:nil];
        [session setActive:YES error:nil];
    }
    if (!_synthesizer) {
        _synthesizer = [[AVSpeechSynthesizer alloc] init];
        _synthesizer.delegate = self;
    }
    _utterance = [AVSpeechUtterance speechUtteranceWithString:text];
    _utterance.voice = [self voice];
    /* 50 is the system's own speed. */
    NSNumber *speed = [NSUserDefaults.standardUserDefaults objectForKey:@"luna.speed"];
    _utterance.rate = AVSpeechUtteranceDefaultSpeechRate * (0.7f + 0.006f * (speed ? speed.floatValue : 50));
    [_synthesizer speakUtterance:_utterance];
}

- (void)hush {
    _utterance = nil;
    [_synthesizer stopSpeakingAtBoundary:AVSpeechBoundaryImmediate];
    if (_request && !_waiting) [self end];
    else if (!_waiting) ++_turn;
    [self settle];
}

- (void)speechSynthesizer:(AVSpeechSynthesizer *)synthesizer
    didFinishSpeechUtterance:(AVSpeechUtterance *)utterance {
    (void)synthesizer;
    onMain(^{
        if (utterance != self->_utterance) return;
        self->_utterance = nil;
        if (!self->_always)
            [AVAudioSession.sharedInstance setActive:NO
                                         withOptions:AVAudioSessionSetActiveOptionNotifyOthersOnDeactivation error:nil];
        post(LUNA_SPOKEN, @"");
        [self settle];
    });
}
@end

static Voice *voice;

void luna_stay_on(int32_t on) { onMain(^{ [voice stayOn:on != 0]; }); }

int32_t luna_in_front(void) {
    __block BOOL front = YES;
    dispatch_sync(dispatch_get_main_queue(), ^{ front = UIApplication.sharedApplication.applicationState == UIApplicationStateActive; });
    return front;
}

void luna_listen(void) { onMain(^{ [voice listen]; }); }
void luna_listen_stop(void) { onMain(^{ [voice stopListening]; }); }
void luna_hush(void) { onMain(^{ [voice hush]; }); }
void luna_say(const char *text) {
    @autoreleasepool {
        NSString *words = string(text);
        onMain(^{ [voice say:words after:NO]; });
    }
}
void luna_say_more(const char *text) {
    @autoreleasepool {
        NSString *words = string(text);
        onMain(^{ [voice say:words after:YES]; });
    }
}

int32_t luna_voices(void) {
    @autoreleasepool {
        NSMutableArray *lines = [NSMutableArray array];
        for (AVSpeechSynthesisVoice *one in AVSpeechSynthesisVoice.speechVoices) {
            if (![one.language isEqualToString:voiceLocale()]) continue;
            NSString *better = one.quality == AVSpeechSynthesisVoiceQualityDefault ? @"" : @"  \u2726";
            [lines addObject:@[ one.identifier, [one.name stringByAppendingString:better] ]];
        }
        luna_keep(lines);
        return (int32_t)lines.count;
    }
}

/* ---- people */

static dispatch_queue_t work(void) {
    static dispatch_queue_t queue;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        queue = dispatch_queue_create("org.moonfall.work",
            dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INITIATED, 0));
    });
    return queue;
}

static BOOL almost(NSString *a, NSString *b) {
    /* One letter more, less or different: dictation writes Luiza for Luisa. */
    if (a.length < 4 || b.length < 4 || labs((long)a.length - (long)b.length) > 1) return NO;
    NSUInteger i = 0, j = 0, misses = 0;
    while (i < a.length && j < b.length) {
        if ([a characterAtIndex:i] == [b characterAtIndex:j]) {
            ++i;
            ++j;
            continue;
        }
        if (++misses > 1) return NO;
        if (a.length >= b.length) ++i;
        if (b.length >= a.length) ++j;
    }
    return misses + (a.length - i) + (b.length - j) <= 1;
}

/* 0 when a word of the request is nowhere in the name. */
static NSInteger match(NSArray<NSString *> *wanted, NSString *name) {
    NSArray *words = [fold(name) componentsSeparatedByCharactersInSet:NSCharacterSet.alphanumericCharacterSet.invertedSet];
    NSInteger total = 0;
    for (NSString *word in wanted) {
        NSInteger best = 0;
        for (NSString *candidate in words) {
            if (!candidate.length) continue;
            if ([candidate isEqualToString:word]) best = MAX(best, 4);
            else if (word.length > 2 && [candidate hasPrefix:word]) best = MAX(best, 2);
            else if (almost(candidate, word)) best = MAX(best, 1);
        }
        if (!best) return 0;
        total += best;
    }
    return total;
}

static NSString *phone(CNContact *contact) {
    for (CNLabeledValue<CNPhoneNumber *> *number in contact.phoneNumbers)
        if ([number.label isEqualToString:CNLabelPhoneNumberMobile] || [number.label isEqualToString:CNLabelPhoneNumberiPhone])
            return number.value.stringValue;
    return contact.phoneNumbers.firstObject.value.stringValue;
}

void luna_contacts(const char *name) {
    @autoreleasepool {
        NSMutableArray<NSString *> *wanted = [NSMutableArray array];
        for (NSString *word in [fold(string(name)) componentsSeparatedByCharactersInSet:
                                   NSCharacterSet.alphanumericCharacterSet.invertedSet])
            if (word.length) [wanted addObject:word];
        CNContactStore *store = [[CNContactStore alloc] init];
        [store requestAccessForEntityType:CNEntityTypeContacts completionHandler:^(BOOL granted, NSError *error) {
            (void)error;
            if (!granted) {
                post(LUNA_FAILED, @"contacts");
                return;
            }
            dispatch_async(work(), ^{
                CNContactFetchRequest *request = [[CNContactFetchRequest alloc] initWithKeysToFetch:@[
                    [CNContactFormatter descriptorForRequiredKeysForStyle:CNContactFormatterStyleFullName],
                    CNContactNicknameKey, CNContactOrganizationNameKey, CNContactPhoneNumbersKey ]];
                NSMutableArray *lines = [NSMutableArray array];
                __block NSInteger best = 1;
                [store enumerateContactsWithFetchRequest:request error:nil usingBlock:^(CNContact *contact, BOOL *stop) {
                    (void)stop;
                    NSString *number = phone(contact);
                    if (!number.length || !wanted.count) return;
                    NSString *full = [CNContactFormatter stringFromContact:contact style:CNContactFormatterStyleFullName];
                    if (!full.length) full = contact.organizationName;
                    const NSInteger score = MAX(match(wanted, full ?: @""), match(wanted, contact.nickname));
                    if (score < best) return;
                    if (score > best) [lines removeAllObjects];
                    best = score;
                    [lines addObject:@[ full.length ? full : number, number ]];
                }];
                [lines sortUsingComparator:^NSComparisonResult(NSArray *a, NSArray *b) {
                    return [a[0] localizedCaseInsensitiveCompare:b[0]];
                }];
                if (lines.count > 12) [lines removeObjectsInRange:NSMakeRange(12, lines.count - 12)];
                deliver(lines, LUNA_CONTACTS);
            });
        }];
    }
}

static NSString *dialed(NSString *number) {
    NSCharacterSet *other = [NSCharacterSet characterSetWithCharactersInString:@"0123456789+*#"].invertedSet;
    return [[number componentsSeparatedByCharactersInSet:other] componentsJoinedByString:@""];
}

static NSString *escaped(NSString *text) {
    NSCharacterSet *plain = [NSCharacterSet characterSetWithCharactersInString:
        @"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~"];
    return [text stringByAddingPercentEncodingWithAllowedCharacters:plain] ?: @"";
}

static void open_address(NSString *address, NSString *otherwise) {
    onMain(^{
        NSURL *url = [NSURL URLWithString:address];
        if (!url) {
            post(LUNA_NOT_OPENED, @"");
            return;
        }
        [UIApplication.sharedApplication openURL:url options:@{} completionHandler:^(BOOL opened) {
            if (opened) return;
            if (otherwise) open_address(otherwise, nil);
            else post(LUNA_NOT_OPENED, @"");
        }];
    });
}

/* iOS shows the number and asks before it calls. */
void luna_call(const char *number) {
    @autoreleasepool {
        open_address([@"tel:" stringByAppendingString:escaped(dialed(string(number)))], nil);
    }
}

/* WhatsApp wants the country; a number saved without it is from the phone's region. */
static NSString *international(NSString *number) {
    NSString *digits = dialed(number);
    if ([digits hasPrefix:@"+"]) return [digits substringFromIndex:1];
    if ([digits hasPrefix:@"00"]) return [digits substringFromIndex:2];
    NSDictionary *codes = @{ @"BR": @"55", @"PT": @"351", @"US": @"1", @"CA": @"1", @"GB": @"44",
                             @"AO": @"244", @"MZ": @"258", @"IE": @"353", @"AU": @"61" };
    NSString *code = codes[NSLocale.currentLocale.countryCode ?: @""];
    while ([digits hasPrefix:@"0"]) digits = [digits substringFromIndex:1];
    const BOOL complete = [code isEqualToString:@"55"] && digits.length >= 12 && [digits hasPrefix:code];
    return code && !complete ? [code stringByAppendingString:digits] : digits;
}

@interface Presenter : NSObject <MFMessageComposeViewControllerDelegate, UIImagePickerControllerDelegate,
                                 UINavigationControllerDelegate, UNUserNotificationCenterDelegate>
@end

@implementation Presenter
- (void)messageComposeViewController:(MFMessageComposeViewController *)controller
                 didFinishWithResult:(MessageComposeResult)result {
    (void)result;
    [controller dismissViewControllerAnimated:YES completion:nil];
}
- (void)imagePickerController:(UIImagePickerController *)picker
    didFinishPickingMediaWithInfo:(NSDictionary<UIImagePickerControllerInfoKey, id> *)info {
    UIImage *image = info[UIImagePickerControllerOriginalImage];
    if (image) UIImageWriteToSavedPhotosAlbum(image, nil, NULL, NULL);
    [picker dismissViewControllerAnimated:YES completion:nil];
}
- (void)imagePickerControllerDidCancel:(UIImagePickerController *)picker {
    [picker dismissViewControllerAnimated:YES completion:nil];
}
/* A timer also shows while the app is open. */
- (void)userNotificationCenter:(UNUserNotificationCenter *)center willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))completion {
    (void)center;
    (void)notification;
    completion(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList |
               UNNotificationPresentationOptionSound);
}
@end

static Presenter *presenter;

/* The person always sends it: neither app lets another one do that. */
void luna_message(const char *number, const char *text, int32_t whatsapp) {
    @autoreleasepool {
        NSString *to = string(number), *body = string(text);
        if (whatsapp) {
            NSString *phone = international(to);
            open_address([NSString stringWithFormat:@"whatsapp://send?phone=%@&text=%@", phone, escaped(body)],
                         [NSString stringWithFormat:@"https://wa.me/%@?text=%@", phone, escaped(body)]);
            return;
        }
        onMain(^{
            if (!MFMessageComposeViewController.canSendText) {
                post(LUNA_FAILED, @"message");
                return;
            }
            MFMessageComposeViewController *sheet = [[MFMessageComposeViewController alloc] init];
            sheet.messageComposeDelegate = presenter;
            sheet.recipients = @[ dialed(to) ];
            sheet.body = body;
            [top() presentViewController:sheet animated:YES completion:nil];
        });
    }
}

/* ---- calendar, reminders and timers */

static EKEventStore *events(void) {
    static EKEventStore *store;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ store = [[EKEventStore alloc] init]; });
    return store;
}

static void with_access(EKEntityType type, dispatch_block_t then) {
    void (^answer)(BOOL, NSError *) = ^(BOOL granted, NSError *error) {
        (void)error;
        if (granted) dispatch_async(work(), then);
        else post(LUNA_FAILED, type == EKEntityTypeEvent ? @"calendar" : @"reminders");
    };
    if (@available(iOS 17.0, *)) {
        if (type == EKEntityTypeEvent) [events() requestFullAccessToEventsWithCompletion:answer];
        else [events() requestFullAccessToRemindersWithCompletion:answer];
    } else {
        [events() requestAccessToEntityType:type completion:answer];
    }
}

static NSString *lastEvent; /* on the work queue */

void luna_event(const char *title, int32_t date, int32_t minute) {
    @autoreleasepool {
        NSString *name = string(title);
        with_access(EKEntityTypeEvent, ^{
            EKEvent *event = [EKEvent eventWithEventStore:events()];
            event.title = name;
            event.startDate = [calendar() dateFromComponents:components(date, MAX(minute, 0))];
            event.allDay = minute < 0;
            event.endDate = minute < 0 ? event.startDate : [event.startDate dateByAddingTimeInterval:3600];
            event.calendar = events().defaultCalendarForNewEvents;
            if (minute >= 0) [event addAlarm:[EKAlarm alarmWithRelativeOffset:-15 * 60]];
            if (event.calendar && [events() saveEvent:event span:EKSpanThisEvent commit:YES error:nil]) {
                lastEvent = event.eventIdentifier;
                post(LUNA_SAVED, @"event");
            } else {
                post(LUNA_FAILED, @"save");
            }
        });
    }
}

void luna_event_undo(void) {
    with_access(EKEntityTypeEvent, ^{
        EKEvent *event = lastEvent ? [events() eventWithIdentifier:lastEvent] : nil;
        lastEvent = nil;
        if (event && [events() removeEvent:event span:EKSpanThisEvent commit:YES error:nil]) post(LUNA_SAVED, @"undone");
        else post(LUNA_FAILED, @"save");
    });
}

void luna_reminders(void) {
    with_access(EKEntityTypeReminder, ^{
        NSPredicate *open = [events() predicateForIncompleteRemindersWithDueDateStarting:nil ending:nil calendars:nil];
        [events() fetchRemindersMatchingPredicate:open completion:^(NSArray<EKReminder *> *reminders) {
            NSDateFormatter *when = [[NSDateFormatter alloc] init];
            when.dateFormat = @"yyyy-MM-dd HH:mm";
            NSMutableArray *lines = [NSMutableArray array];
            for (EKReminder *reminder in reminders) {
                NSDate *due = reminder.dueDateComponents ? [calendar() dateFromComponents:reminder.dueDateComponents] : nil;
                [lines addObject:@[ due ? [when stringFromDate:due] : @"", reminder.title ?: @"", @"" ]];
            }
            deliver(lines, LUNA_EVENTS);
        }];
    });
}

void luna_agenda(int32_t date, int32_t days) {
    with_access(EKEntityTypeEvent, ^{
        NSDate *start = [calendar() dateFromComponents:components(date, 0)];
        NSDate *end = [calendar() dateByAddingUnit:NSCalendarUnitDay value:MIN(MAX(days, 1), 366) toDate:start options:0];
        NSArray<EKEvent *> *day = [events() eventsMatchingPredicate:
            [events() predicateForEventsWithStartDate:start endDate:end calendars:nil]];
        day = [day sortedArrayUsingSelector:@selector(compareStartDateWithEvent:)];
        NSDateFormatter *time = [[NSDateFormatter alloc] init];
        time.dateStyle = NSDateFormatterNoStyle;
        time.timeStyle = NSDateFormatterShortStyle;
        NSDateFormatter *name = [[NSDateFormatter alloc] init];
        name.dateFormat = @"yyyy-MM-dd";
        NSMutableArray *lines = [NSMutableArray array];
        for (EKEvent *event in day)
            [lines addObject:@[ event.allDay ? (english() ? @"All day" : @"Dia todo") : [time stringFromDate:event.startDate],
                                event.title ?: @"", [name stringFromDate:event.startDate] ]];
        deliver(lines, LUNA_EVENTS);
    });
}

void luna_remind(const char *title, int32_t date, int32_t minute) {
    @autoreleasepool {
        NSString *name = string(title);
        with_access(EKEntityTypeReminder, ^{
            EKReminder *reminder = [EKReminder reminderWithEventStore:events()];
            reminder.title = name;
            reminder.calendar = events().defaultCalendarForNewReminders;
            reminder.dueDateComponents = components(date, minute);
            NSDate *due = [calendar() dateFromComponents:components(date, minute)];
            [reminder addAlarm:[EKAlarm alarmWithAbsoluteDate:due]];
            const BOOL saved = reminder.calendar && [events() saveReminder:reminder commit:YES error:nil];
            post(saved ? LUNA_SAVED : LUNA_FAILED, saved ? @"reminder" : @"save");
        });
    }
}

static void notify(NSString *title, NSArray<UNNotificationTrigger *> *triggers) {
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionSound
                          completionHandler:^(BOOL granted, NSError *error) {
        (void)error;
        if (!granted) {
            post(LUNA_FAILED, @"notifications");
            return;
        }
        UNMutableNotificationContent *content = [[UNMutableNotificationContent alloc] init];
        content.title = title;
        content.body = @"MoonFall";
        content.sound = UNNotificationSound.defaultSound;
        dispatch_group_t all = dispatch_group_create();
        __block BOOL failed = NO;
        for (UNNotificationTrigger *trigger in triggers) {
            dispatch_group_enter(all);
            [center addNotificationRequest:[UNNotificationRequest requestWithIdentifier:NSUUID.UUID.UUIDString
                                                                                content:content trigger:trigger]
                     withCompletionHandler:^(NSError *problem) {
                onMain(^{
                    if (problem) failed = YES;
                    dispatch_group_leave(all);
                });
            }];
        }
        dispatch_group_notify(all, dispatch_get_main_queue(), ^{
            post(failed ? LUNA_FAILED : LUNA_SAVED, failed ? @"save" : @"timer");
        });
    }];
}

void luna_timer(const char *title, int32_t seconds) {
    @autoreleasepool {
        notify(string(title), @[ [UNTimeIntervalNotificationTrigger triggerWithTimeInterval:MAX(seconds, 1) repeats:NO] ]);
    }
}

/* A notification rings once, so an alarm is a few of them. */
void luna_alarm(const char *title, int32_t date, int32_t minute) {
    @autoreleasepool {
        NSDate *at = [calendar() dateFromComponents:components(date, minute)];
        NSMutableArray *triggers = [NSMutableArray array];
        for (int i = 0; i < 5; ++i) {
            NSDateComponents *when = [calendar()
                components:NSCalendarUnitYear | NSCalendarUnitMonth | NSCalendarUnitDay | NSCalendarUnitHour |
                           NSCalendarUnitMinute | NSCalendarUnitSecond
                  fromDate:[at dateByAddingTimeInterval:i * 20]];
            [triggers addObject:[UNCalendarNotificationTrigger triggerWithDateMatchingComponents:when repeats:NO]];
        }
        notify(string(title), triggers);
    }
}

/* ---- photos, on the work queue */

enum { SHOWN_MAX = 90, SMALL = 300, LARGE = 2048, READ = 1024 };

static NSArray<PHAsset *> *shownPhotos;
static NSURL *openPhoto; /* main queue */
static _Atomic(int) photoSearch;

static NSURL *folder(NSSearchPathDirectory place) {
    NSURL *url = [[NSFileManager.defaultManager URLsForDirectory:place inDomains:NSUserDomainMask].firstObject
        URLByAppendingPathComponent:@"MoonFall" isDirectory:YES];
    [NSFileManager.defaultManager createDirectoryAtURL:url withIntermediateDirectories:YES attributes:nil error:nil];
    return url;
}

static UIImage *picture(PHAsset *asset, CGFloat side, PHImageContentMode mode, BOOL download) {
    PHImageRequestOptions *options = [[PHImageRequestOptions alloc] init];
    options.synchronous = YES;
    options.networkAccessAllowed = download;
    options.deliveryMode = PHImageRequestOptionsDeliveryModeHighQualityFormat;
    options.resizeMode = mode == PHImageContentModeAspectFill ? PHImageRequestOptionsResizeModeExact
                                                              : PHImageRequestOptionsResizeModeFast;
    __block UIImage *out = nil;
    [PHImageManager.defaultManager requestImageForAsset:asset targetSize:CGSizeMake(side, side) contentMode:mode
        options:options resultHandler:^(UIImage *image, NSDictionary *info) {
            (void)info;
            out = image;
        }];
    return out;
}

/* A file name that says which photo and size it is, so that a copy is made once. */
static NSString *copy_photo(PHAsset *asset, CGFloat side, PHImageContentMode mode) {
    NSString *name = [[asset.localIdentifier componentsSeparatedByCharactersInSet:
        NSCharacterSet.alphanumericCharacterSet.invertedSet] componentsJoinedByString:@"-"];
    const long changed = (long)asset.modificationDate.timeIntervalSince1970;
    NSURL *file = [folder(NSCachesDirectory) URLByAppendingPathComponent:
        [NSString stringWithFormat:@"%@-%ld-%d.jpg", name, changed, (int)side]];
    if ([NSFileManager.defaultManager fileExistsAtPath:file.path]) return file.path;
    /* Redrawn at one pixel a point: the size that was asked for is only a hint. */
    UIImage *image = picture(asset, side, mode, side > SMALL) ?: picture(asset, side, mode, YES);
    if (!image) return nil;
    const CGFloat longest = MAX(image.size.width, image.size.height) * image.scale;
    const CGFloat ratio = MIN(1, side * 1.5 / MAX(longest, 1)) * image.scale;
    const CGSize size = CGSizeMake(MAX(1, floor(image.size.width * ratio)), MAX(1, floor(image.size.height * ratio)));
    UIGraphicsImageRendererFormat *format = [UIGraphicsImageRendererFormat preferredFormat];
    format.scale = 1;
    format.opaque = YES;
    NSData *data = [[[UIGraphicsImageRenderer alloc] initWithSize:size format:format]
        JPEGDataWithCompressionQuality:0.85 actions:^(UIGraphicsImageRendererContext *context) {
            (void)context;
            [image drawInRect:CGRectMake(0, 0, size.width, size.height)];
        }];
    return [data writeToURL:file atomically:YES] ? file.path : nil;
}

/* What Vision sees in a photo and the text in it. */
static NSDictionary *read_photo(PHAsset *asset) {
    CGImageRef image = picture(asset, READ, PHImageContentModeAspectFit, NO).CGImage;
    if (!image) return nil;
    VNClassifyImageRequest *classify = [[VNClassifyImageRequest alloc] init];
    VNRecognizeTextRequest *text = [[VNRecognizeTextRequest alloc] init];
    text.recognitionLevel = VNRequestTextRecognitionLevelFast;
    text.usesLanguageCorrection = NO;
    VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:image options:@{}];
    /* Apart, so that one that is not available does not stop the other. */
    const BOOL seen = [handler performRequests:@[ classify ] error:nil];
    const BOOL read = [handler performRequests:@[ text ] error:nil];
    if (!seen && !read) return nil;
    NSMutableArray *labels = [NSMutableArray array];
    for (VNClassificationObservation *label in classify.results)
        if (label.confidence >= 0.3f) [labels addObject:label.identifier.lowercaseString];
    NSMutableArray *words = [NSMutableArray array];
    for (VNRecognizedTextObservation *line in text.results) {
        NSString *found = [line topCandidates:1].firstObject.string;
        if (found) [words addObject:fold(found)];
    }
    NSString *all = [words componentsJoinedByString:@" "];
    return @{ @"labels": labels, @"text": all.length > 2000 ? [all substringToIndex:2000] : all };
}

static BOOL has_label(NSArray<NSString *> *labels, NSString *wanted) {
    for (NSString *label in labels) {
        if ([label isEqualToString:wanted]) return YES;
        /* "golden_retriever_dog" is a dog; "hotdog" is not. */
        if ([[label componentsSeparatedByString:@"_"] containsObject:wanted]) return YES;
    }
    return NO;
}

static NSInteger count_concepts(NSDictionary *seen, NSArray<NSArray *> *concepts) {
    NSInteger hits = 0;
    for (NSArray *concept in concepts) {
        NSString *word = concept[0];
        BOOL hit = has_label(seen[@"labels"], word) || (word.length > 2 && [seen[@"text"] containsString:word]);
        for (NSString *label in concept[1]) hit = hit || has_label(seen[@"labels"], label);
        hits += hit;
    }
    return hits;
}

static void search_photos(NSArray<NSArray *> *concepts, int32_t month, int32_t year, int search) {
    PHFetchOptions *options = [[PHFetchOptions alloc] init];
    options.sortDescriptors = @[ [NSSortDescriptor sortDescriptorWithKey:@"creationDate" ascending:NO] ];
    if (year) {
        NSDate *from = [calendar() dateFromComponents:components(year * 10000 + (month ?: 1) * 100 + 1, 0)];
        NSDate *to = [calendar() dateByAddingUnit:month ? NSCalendarUnitMonth : NSCalendarUnitYear value:1 toDate:from options:0];
        options.predicate = [NSPredicate predicateWithFormat:@"creationDate >= %@ AND creationDate < %@", from, to];
    }
    PHFetchResult<PHAsset *> *all = [PHAsset fetchAssetsWithMediaType:PHAssetMediaTypeImage options:options];
    NSURL *file = [folder(NSApplicationSupportDirectory) URLByAppendingPathComponent:@"photos.plist"];
    NSMutableDictionary *index = [[NSDictionary dictionaryWithContentsOfURL:file error:nil] mutableCopy] ?:
        [NSMutableDictionary dictionary];
    NSMutableArray<PHAsset *> *best = [NSMutableArray array];
    NSInteger hits = 1, fresh = 0;
    NSCalendar *days = calendar();
    for (NSUInteger i = 0; i < all.count; ++i) {
        if (photoSearch != search) break;
        @autoreleasepool {
            PHAsset *asset = all[i];
            if (month && !year && [days component:NSCalendarUnitMonth fromDate:asset.creationDate ?: NSDate.distantPast] != month) continue;
            if (!concepts.count) {
                [best addObject:asset];
                if (best.count == SHOWN_MAX) break;
                continue;
            }
            NSString *key = [NSString stringWithFormat:@"%@ %ld", asset.localIdentifier,
                                                       (long)asset.modificationDate.timeIntervalSince1970];
            NSDictionary *seen = index[key];
            if (!seen) {
                seen = read_photo(asset);
                if (seen) {
                    index[key] = seen;
                    if (++fresh % 200 == 0) [index writeToURL:file error:nil];
                }
                if (i % 10 == 0)
                    post(LUNA_SEARCHING, [NSString stringWithFormat:english() ? @"%lu of %lu photos" : @"%lu de %lu fotos",
                                                                    (unsigned long)i + 1, (unsigned long)all.count]);
            }
            const NSInteger score = seen ? count_concepts(seen, concepts) : 0;
            if (score < hits) continue;
            if (score > hits) [best removeAllObjects];
            hits = score;
            if (best.count < SHOWN_MAX) [best addObject:asset];
            if (best.count == SHOWN_MAX && hits == (NSInteger)concepts.count) break;
        }
    }
    if (fresh) [index writeToURL:file error:nil];
    if (photoSearch != search) return;
    NSMutableArray *lines = [NSMutableArray array];
    NSMutableArray *kept = [NSMutableArray array];
    for (PHAsset *asset in best) {
        @autoreleasepool {
            NSString *path = copy_photo(asset, SMALL, PHImageContentModeAspectFill);
            if (!path) continue;
            [kept addObject:asset];
            [lines addObject:@[ path, [NSString stringWithFormat:@"%lu", (unsigned long)kept.count] ]];
        }
    }
    if (photoSearch != search) return;
    shownPhotos = kept;
    deliver(lines, LUNA_PHOTOS);
}

void luna_photos(const char *text, int32_t month, int32_t year) {
    @autoreleasepool {
        NSMutableArray *concepts = [NSMutableArray array];
        for (NSString *part in [string(text) componentsSeparatedByString:@" "]) {
            NSRange equal = [part rangeOfString:@"="];
            if (equal.location == NSNotFound || !equal.location) continue;
            NSString *labels = [part substringFromIndex:equal.location + 1];
            [concepts addObject:@[ [part substringToIndex:equal.location],
                                   labels.length ? [labels componentsSeparatedByString:@","] : @[] ]];
        }
        const int search = ++photoSearch;
        [PHPhotoLibrary requestAuthorizationForAccessLevel:PHAccessLevelReadWrite handler:^(PHAuthorizationStatus status) {
            if (status == PHAuthorizationStatusAuthorized || status == PHAuthorizationStatusLimited)
                dispatch_async(work(), ^{ search_photos(concepts, month, year, search); });
            else
                post(LUNA_FAILED, @"photos");
        }];
    }
}

void luna_photo_open(int32_t index) {
    dispatch_async(work(), ^{
        if (index < 0 || index >= (int32_t)shownPhotos.count) return;
        NSString *path = copy_photo(shownPhotos[index], LARGE, PHImageContentModeAspectFit);
        if (!path) return;
        onMain(^{
            openPhoto = [NSURL fileURLWithPath:path];
            post(LUNA_PHOTO, path);
        });
    });
}

void luna_photo_share(void) {
    onMain(^{
        UIViewController *from = top();
        if (!openPhoto || !from) return;
        UIActivityViewController *sheet = [[UIActivityViewController alloc] initWithActivityItems:@[ openPhoto ]
                                                                            applicationActivities:nil];
        sheet.popoverPresentationController.sourceView = from.view;
        sheet.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMaxX(from.view.bounds) - 76, 60, 1, 1);
        [from presentViewController:sheet animated:YES completion:nil];
    });
}

static NSMutableArray<NSNumber *> *marked; /* the program's thread */

int32_t luna_photo_marked(int32_t index) {
    @autoreleasepool {
        const NSUInteger at = [marked indexOfObject:@(index)];
        return !marked || at == NSNotFound ? 0 : (int32_t)at + 1;
    }
}

void luna_photo_mark(int32_t index) {
    @autoreleasepool {
        if (!marked || index < 0) marked = [NSMutableArray array];
        if (index < 0) return;
        if ([marked containsObject:@(index)]) [marked removeObject:@(index)];
        else [marked addObject:@(index)];
    }
}

void luna_photos_send(const char *number, const char *text) {
    @autoreleasepool {
        NSString *to = string(number), *body = string(text);
        NSArray<NSNumber *> *these = [marked copy];
        marked = [NSMutableArray array];
        dispatch_async(work(), ^{
            NSMutableArray<NSURL *> *files = [NSMutableArray array];
            for (NSNumber *index in these) {
                if (index.intValue >= (int32_t)shownPhotos.count) continue;
                NSString *path = copy_photo(shownPhotos[index.unsignedIntegerValue], LARGE, PHImageContentModeAspectFit);
                if (path) [files addObject:[NSURL fileURLWithPath:path]];
            }
            onMain(^{
                UIViewController *from = top();
                if (!files.count || !from) {
                    post(LUNA_FAILED, @"send");
                    return;
                }
                if (to.length && MFMessageComposeViewController.canSendText && MFMessageComposeViewController.canSendAttachments) {
                    MFMessageComposeViewController *sheet = [[MFMessageComposeViewController alloc] init];
                    sheet.messageComposeDelegate = presenter;
                    sheet.recipients = @[ dialed(to) ];
                    sheet.body = body;
                    for (NSURL *file in files) [sheet addAttachmentURL:file withAlternateFilename:nil];
                    [from presentViewController:sheet animated:YES completion:nil];
                    return;
                }
                /* No app lets another one choose the person for a photo: the sheet has them all. */
                NSArray *items = body.length ? [files arrayByAddingObject:(id)body] : files;
                UIActivityViewController *sheet = [[UIActivityViewController alloc] initWithActivityItems:items applicationActivities:nil];
                sheet.popoverPresentationController.sourceView = from.view;
                sheet.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(from.view.bounds), 80, 1, 1);
                [from presentViewController:sheet animated:YES completion:nil];
            });
        });
    }
}

/* ---- the device */

void luna_camera(void) {
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:^(BOOL granted) {
        onMain(^{
            if (!granted || ![UIImagePickerController isSourceTypeAvailable:UIImagePickerControllerSourceTypeCamera]) {
                post(LUNA_FAILED, @"camera");
                return;
            }
            UIImagePickerController *camera = [[UIImagePickerController alloc] init];
            camera.sourceType = UIImagePickerControllerSourceTypeCamera;
            camera.delegate = presenter;
            [top() presentViewController:camera animated:YES completion:nil];
        });
    }];
}

int32_t luna_torch(int32_t on) {
    @autoreleasepool {
        AVCaptureDevice *device = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeVideo];
        if (!device.hasTorch || ![device lockForConfiguration:nil]) return 0;
        const AVCaptureTorchMode mode = on ? AVCaptureTorchModeOn : AVCaptureTorchModeOff;
        const BOOL can = [device isTorchModeSupported:mode] && (!on || device.torchAvailable);
        if (can) device.torchMode = mode;
        [device unlockForConfiguration];
        return can;
    }
}

int32_t luna_battery(void) {
    __block float level = -1;
    dispatch_sync(dispatch_get_main_queue(), ^{
        UIDevice.currentDevice.batteryMonitoringEnabled = YES;
        level = UIDevice.currentDevice.batteryLevel;
    });
    return level < 0 ? -1 : (int32_t)lroundf(level * 100);
}

void luna_brightness(int32_t percent) {
    onMain(^{ top().view.window.windowScene.screen.brightness = percent / 100.0; });
}

void luna_open(const char *address, const char *text) {
    @autoreleasepool {
        NSString *start = string(address), *words = escaped(string(text));
        NSString *scheme = [start componentsSeparatedByString:@":"].firstObject;
        NSDictionary *pages = @{
            @"youtube": @"https://www.youtube.com", @"instagram": @"https://www.instagram.com",
            @"fb": @"https://www.facebook.com", @"twitter": @"https://x.com", @"tiktok": @"https://www.tiktok.com",
            @"nflx": @"https://www.netflix.com", @"discord": @"https://discord.com/app",
            @"googlegmail": @"https://mail.google.com", @"comgooglemaps": @"https://maps.google.com" };
        NSString *otherwise = pages[scheme];
        if ([scheme isEqualToString:@"spotify"])
            otherwise = words.length ? [@"https://open.spotify.com/search/" stringByAppendingString:words] : @"https://open.spotify.com";
        open_address([start stringByAppendingString:words], otherwise);
    }
}

int main(void) {
    @autoreleasepool {
        foundLock = [[NSObject alloc] init];
        luna_chats_load();
        voice = [[Voice alloc] init];
        presenter = [[Presenter alloc] init];
        // Suspend only the avatar timer. Voice, replies and the island still receive events.
        for (NSNotificationName name in @[UIApplicationWillResignActiveNotification,
                                          UIApplicationDidBecomeActiveNotification,
                                          UIAccessibilityReduceMotionStatusDidChangeNotification]) {
            [NSNotificationCenter.defaultCenter addObserverForName:name object:nil queue:NSOperationQueue.mainQueue
                                                        usingBlock:^(NSNotification *note) {
                BOOL visible = ![note.name isEqualToString:UIApplicationWillResignActiveNotification] &&
                               UIApplication.sharedApplication.applicationState == UIApplicationStateActive;
                post(LUNA_FACE_MOTION, !visible ? @"background" : UIAccessibilityIsReduceMotionEnabled() ? @"off" : @"on");
            }];
        }
        UNUserNotificationCenter.currentNotificationCenter.delegate = presenter;
        /* From a shortcut, the Action button or a tap on the back of the phone. */
        [NSNotificationCenter.defaultCenter addObserverForName:@"MocidaOpenURL" object:nil queue:nil
                                                    usingBlock:^(NSNotification *note) {
            NSURL *url = note.object;
            /* moonfall://show, from the Dynamic Island, only brings the app back. */
            if ([url.scheme isEqualToString:@"moonfall"] && ![url.host isEqualToString:@"show"]) post(LUNA_WAKE, @"");
        }];
    }
    return UINativeApp_Main(mikasa_run);
}

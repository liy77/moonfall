#import <AVFoundation/AVFoundation.h>
#include <uikit/native_app.h>
#include "speech.h"

@interface MFReader : NSObject <AVSpeechSynthesizerDelegate>
@property(nonatomic, strong) AVSpeechSynthesizer *synth;
@property(nonatomic, strong) AVSpeechUtterance *active;
@end

@implementation MFReader
- (void)finish:(AVSpeechUtterance *)utterance code:(int32_t)code {
    // A late cancellation must not reset a newer reading.
    if (!utterance || utterance != self.active) return;
    self.active = nil;
    UINativeApp_Post(code, "");
}

- (void)speechSynthesizer:(AVSpeechSynthesizer *)synth didFinishSpeechUtterance:(AVSpeechUtterance *)utterance {
    dispatch_async(dispatch_get_main_queue(), ^{ [self finish:utterance code:1]; });
}

- (void)speechSynthesizer:(AVSpeechSynthesizer *)synth didCancelSpeechUtterance:(AVSpeechUtterance *)utterance {
    dispatch_async(dispatch_get_main_queue(), ^{ [self finish:utterance code:0]; });
}
@end

static MFReader *reader;

int32_t MFSpeakText(const char *utf8, int32_t speed, int32_t language) {
    @autoreleasepool {
        if (!utf8) return 0;
        NSString *draft = [NSString stringWithUTF8String:utf8];
        NSString *text = [draft stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
        if (!text.length) return 0;
        dispatch_async(dispatch_get_main_queue(), ^{
            if (!reader) {
                reader = [MFReader new];
                reader.synth = [AVSpeechSynthesizer new];
                reader.synth.delegate = reader;
            }
            AVSpeechUtterance *line = [AVSpeechUtterance speechUtteranceWithString:text];
            line.voice = [AVSpeechSynthesisVoice voiceWithLanguage:(language == 1 ? @"en-US" : @"pt-BR")];
            line.rate = AVSpeechUtteranceDefaultSpeechRate * (speed == 1 ? 1.2f : speed == 2 ? 0.8f : 1.f);
            if (reader.active) [reader.synth stopSpeakingAtBoundary:AVSpeechBoundaryImmediate];
            reader.active = line;
            [reader.synth speakUtterance:line];
        });
        return 1;
    }
}

void MFStop(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        AVSpeechUtterance *line = reader.active;
        [reader.synth stopSpeakingAtBoundary:AVSpeechBoundaryImmediate];
        [reader finish:line code:0];
    });
}

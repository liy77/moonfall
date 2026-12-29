#import <UIKit/UIKit.h>
#include "speech.h"
#include <uikit/native_app.h>

extern int mikasa_run(void);

// Validate the numeric protocol at build time, before installing on a phone.
_Static_assert(UI_NATIVE_TEXT == 1 && UI_NATIVE_BUTTON == 2 && UI_NATIVE_IMAGE == 6 &&
               UI_NATIVE_SCROLL == 9 && UI_NATIVE_TEXTAREA == 32 && UI_NATIVE_DARK == 2 &&
               UI_NATIVE_TEXT_CENTER == 1 && UI_NATIVE_TEXT_WORD_WRAP == 4 &&
               UI_NATIVE_SCROLL_VERTICAL == 2 && UI_NATIVE_APP_LAYOUT == -2 &&
               UI_NATIVE_APP_CLOSED == -3 && UI_NATIVE_APP_POSTED == -4, "Update voice.mika");

// The editor snapshot belongs to the Mikasa thread. Only an immutable copy
// crosses to the main queue. Nothing is written to disk or sent to a provider.
static NSString *draft;

void MFSaveEdit(void) {
    @autoreleasepool {
        draft = [NSString stringWithUTF8String:UINativeApp_EventText()];
    }
}

void MFSetLuna(int32_t control, int32_t talking) {
    @autoreleasepool {
        NSString *path = [NSBundle.mainBundle pathForResource:talking ? @"talk-0" : @"0" ofType:@"png"];
        if (path) UINativeApp_Asset(control, path.fileSystemRepresentation, UI_NATIVE_FIT_CONTAIN);
    }
}

int32_t MFSpeak(int32_t speed) {
    @autoreleasepool {
        if (![draft stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet].length)
            return 0;
        dispatch_async(dispatch_get_main_queue(), ^{
            [UIApplication.sharedApplication sendAction:@selector(resignFirstResponder) to:nil from:nil forEvent:nil];
        });
        return MFSpeakText(draft.UTF8String, speed, 0);
    }
}

int main(void) {
    return UINativeApp_Main(mikasa_run);
}

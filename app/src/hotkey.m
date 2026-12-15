// Global Control+Space push-to-talk (Freefall-style).

#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

static id g_localDown = nil;
static id g_localUp = nil;
static id g_globalDown = nil;
static id g_globalUp = nil;
static void (*g_on_talk)(int down) = NULL;
static BOOL g_talking = NO;

static BOOL MFIsTalkChord(NSEvent* e) {
    NSEventModifierFlags mods = e.modifierFlags
        & (NSEventModifierFlagDeviceIndependentFlagsMask);
    BOOL ctrl = (mods & NSEventModifierFlagControl) != 0;
    // Ignore cmd/opt so we don't steal other chords.
    BOOL extra = (mods & (NSEventModifierFlagCommand | NSEventModifierFlagOption)) != 0;
    return ctrl && !extra && e.keyCode == kVK_Space;
}

static void MFSetTalking(BOOL down) {
    if (g_talking == down) return;
    g_talking = down;
    if (g_on_talk) g_on_talk(down ? 1 : 0);
}

void moonfall_hotkey_start(void (*on_talk)(int)) {
    g_on_talk = on_talk;
    if (g_localDown) return;

    g_localDown = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown
                                                        handler:^NSEvent*(NSEvent* e) {
        if (MFIsTalkChord(e) && !e.isARepeat) {
            MFSetTalking(YES);
            return nil; // swallow while talking
        }
        return e;
    }];
    g_localUp = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyUp
                                                      handler:^NSEvent*(NSEvent* e) {
        if (e.keyCode == kVK_Space || (e.modifierFlags & NSEventModifierFlagControl) == 0) {
            MFSetTalking(NO);
        }
        return e;
    }];
    g_globalDown = [NSEvent addGlobalMonitorForEventsMatchingMask:NSEventMaskKeyDown
                                                          handler:^(NSEvent* e) {
        if (MFIsTalkChord(e) && !e.isARepeat) MFSetTalking(YES);
    }];
    g_globalUp = [NSEvent addGlobalMonitorForEventsMatchingMask:NSEventMaskKeyUp
                                                        handler:^(NSEvent* e) {
        if (e.keyCode == kVK_Space) MFSetTalking(NO);
    }];
    // Also release when Control is lifted.
    [NSEvent addGlobalMonitorForEventsMatchingMask:NSEventMaskFlagsChanged
                                           handler:^(NSEvent* e) {
        if ((e.modifierFlags & NSEventModifierFlagControl) == 0) MFSetTalking(NO);
    }];
}

void moonfall_hotkey_stop(void) {
    if (g_localDown) {
        [NSEvent removeMonitor:g_localDown];
        g_localDown = nil;
    }
    if (g_localUp) {
        [NSEvent removeMonitor:g_localUp];
        g_localUp = nil;
    }
    if (g_globalDown) {
        [NSEvent removeMonitor:g_globalDown];
        g_globalDown = nil;
    }
    if (g_globalUp) {
        [NSEvent removeMonitor:g_globalUp];
        g_globalUp = nil;
    }
    MFSetTalking(NO);
}

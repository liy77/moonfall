// Live TCC status for Accessibility + Screen Recording.

#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>

int moonfall_perm_accessibility_ok(void) {
    return AXIsProcessTrusted() ? 1 : 0;
}

int moonfall_perm_screen_ok(void) {
    if (@available(macOS 10.15, *)) {
        return CGPreflightScreenCaptureAccess() ? 1 : 0;
    }
    return 1;
}

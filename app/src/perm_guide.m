// Grok Build / Permiso-style guide: floating panel over System Settings
// with a draggable MoonFall.app icon so the user can drop it into the list.

#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <QuartzCore/QuartzCore.h>

static NSPanel* g_panel = nil;
static NSTimer* g_timer = nil;
static NSString* g_kind = nil; // @"accessibility" | @"screen"
static NSString* g_appPath = nil;
static NSString* g_appName = nil;
static NSImage* g_appIcon = nil;

@interface MFPassivePanel : NSPanel
@property(nonatomic, assign) BOOL allowKeyForDrag;
@end
@implementation MFPassivePanel
- (BOOL)canBecomeKeyWindow { return self.allowKeyForDrag; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

@interface MFDragRow : NSView <NSDraggingSource, NSPasteboardItemDataProvider>
@property(nonatomic, strong) NSView* chrome;
@property(nonatomic, strong) NSImageView* iconView;
@property(nonatomic, strong) NSTextField* nameLabel;
@property(nonatomic, strong) NSEvent* mouseDownEvent;
@property(nonatomic, assign) BOOL dragStarted;
@end

extern void moonfall_soft_cursor_set_suppressed(int suppressed);

@implementation MFDragRow

- (instancetype)initWithFrame:(NSRect)frame {
    self = [super initWithFrame:frame];
    if (!self) return nil;
    self.wantsLayer = YES;

    _chrome = [[NSView alloc] initWithFrame:NSZeroRect];
    _chrome.wantsLayer = YES;
    _chrome.layer.cornerRadius = 8;
    _chrome.layer.backgroundColor = [[NSColor controlBackgroundColor] colorWithAlphaComponent:0.92].CGColor;
    _chrome.layer.borderWidth = 1;
    _chrome.layer.borderColor = [[NSColor separatorColor] colorWithAlphaComponent:0.35].CGColor;
    _chrome.translatesAutoresizingMaskIntoConstraints = NO;
    [self addSubview:_chrome];

    NSView* iconPad = [[NSView alloc] initWithFrame:NSZeroRect];
    iconPad.wantsLayer = YES;
    iconPad.layer.cornerRadius = 6;
    // Clear pad — transparent Apple-grid icon, no white/black tile behind it.
    iconPad.layer.backgroundColor = [NSColor clearColor].CGColor;
    iconPad.translatesAutoresizingMaskIntoConstraints = NO;
    [_chrome addSubview:iconPad];

    _iconView = [[NSImageView alloc] initWithFrame:NSZeroRect];
    _iconView.imageScaling = NSImageScaleProportionallyUpOrDown;
    _iconView.wantsLayer = YES;
    _iconView.translatesAutoresizingMaskIntoConstraints = NO;
    [iconPad addSubview:_iconView];

    _nameLabel = [NSTextField labelWithString:@"MoonFall"];
    _nameLabel.font = [NSFont systemFontOfSize:15 weight:NSFontWeightSemibold];
    _nameLabel.textColor = [[NSColor labelColor] colorWithAlphaComponent:0.86];
    _nameLabel.editable = NO;
    _nameLabel.selectable = NO;
    _nameLabel.refusesFirstResponder = YES;
    _nameLabel.translatesAutoresizingMaskIntoConstraints = NO;
    [_chrome addSubview:_nameLabel];

    [NSLayoutConstraint activateConstraints:@[
        [_chrome.leadingAnchor constraintEqualToAnchor:self.leadingAnchor],
        [_chrome.trailingAnchor constraintEqualToAnchor:self.trailingAnchor],
        [_chrome.topAnchor constraintEqualToAnchor:self.topAnchor],
        [_chrome.bottomAnchor constraintEqualToAnchor:self.bottomAnchor],

        [iconPad.leadingAnchor constraintEqualToAnchor:_chrome.leadingAnchor constant:10],
        [iconPad.centerYAnchor constraintEqualToAnchor:_chrome.centerYAnchor],
        [iconPad.widthAnchor constraintEqualToConstant:28],
        [iconPad.heightAnchor constraintEqualToConstant:28],

        [_iconView.centerXAnchor constraintEqualToAnchor:iconPad.centerXAnchor],
        [_iconView.centerYAnchor constraintEqualToAnchor:iconPad.centerYAnchor],
        [_iconView.widthAnchor constraintEqualToConstant:22],
        [_iconView.heightAnchor constraintEqualToConstant:22],

        [_nameLabel.leadingAnchor constraintEqualToAnchor:iconPad.trailingAnchor constant:10],
        [_nameLabel.centerYAnchor constraintEqualToAnchor:_chrome.centerYAnchor],
        [_nameLabel.trailingAnchor constraintLessThanOrEqualToAnchor:_chrome.trailingAnchor constant:-12],
    ]];
    return self;
}

- (BOOL)acceptsFirstMouse:(NSEvent*)event {
    (void)event;
    return YES;
}

// Subviews (icon / label / chrome) would otherwise eat the click and
// mouseDown never reaches this view — drag never starts.
- (NSView*)hitTest:(NSPoint)point {
    NSView* hit = [super hitTest:point];
    return hit ? self : nil;
}

- (void)mf_beginFileDrag:(NSEvent*)event {
    if (self.dragStarted) return;
    if (!g_appPath || ![[NSFileManager defaultManager] fileExistsAtPath:g_appPath]) {
        NSLog(@"[moonfall] perm_guide drag: missing app path %@", g_appPath);
        return;
    }
    self.dragStarted = YES;

    // Become key so AppKit accepts the drag session from this panel.
    if ([g_panel isKindOfClass:[MFPassivePanel class]]) {
        ((MFPassivePanel*)g_panel).allowKeyForDrag = YES;
    }
    [g_panel makeKeyAndOrderFront:nil];
    [self.window makeFirstResponder:self];

    NSRect local = [self convertRect:self.chrome.bounds fromView:self.chrome];
    if (NSIsEmptyRect(local)) local = self.bounds;

    // 1) Classic dragFile — most reliable for dropping .app into System Settings.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    BOOL ok = [self dragFile:g_appPath fromRect:local slideBack:YES event:event];
#pragma clang diagnostic pop
    if (ok) {
        NSLog(@"[moonfall] perm_guide dragFile ok %@", g_appPath);
        return;
    }

    // 2) Fallback: NSURL pasteboard writer (file URL + filenames).
    NSURL* url = [NSURL fileURLWithPath:g_appPath isDirectory:YES];
    NSDraggingItem* drag = [[NSDraggingItem alloc] initWithPasteboardWriter:url];
    NSImage* dragImg = g_appIcon ?: [[NSWorkspace sharedWorkspace] iconForFile:g_appPath];
    NSSize sz = NSMakeSize(64, 64);
    [dragImg setSize:sz];
    NSRect frame = NSMakeRect(NSMidX(local) - 32, NSMidY(local) - 32, 64, 64);
    [drag setDraggingFrame:frame contents:dragImg];

    NSDraggingSession* session =
        [self beginDraggingSessionWithItems:@[drag] event:event source:self];
    session.animatesToStartingPositionsOnCancelOrFail = YES;
    NSLog(@"[moonfall] perm_guide session drag %@", g_appPath);
}

- (void)mouseDown:(NSEvent*)event {
    self.mouseDownEvent = event;
    self.dragStarted = NO;
    // Threshold: wait for a small drag so click-to-focus still works.
}

- (void)mouseDragged:(NSEvent*)event {
    if (self.dragStarted || !self.mouseDownEvent) return;
    NSPoint a = [self.mouseDownEvent locationInWindow];
    NSPoint b = [event locationInWindow];
    CGFloat dx = a.x - b.x, dy = a.y - b.y;
    if ((dx * dx + dy * dy) < 9.0) return; // ~3px
    [self mf_beginFileDrag:self.mouseDownEvent];
}

- (void)mouseUp:(NSEvent*)event {
    (void)event;
    self.mouseDownEvent = nil;
    self.dragStarted = NO;
}

- (void)pasteboard:(NSPasteboard*)pb item:(NSPasteboardItem*)item provideDataForType:(NSPasteboardType)type {
    (void)pb;
    if (!g_appPath) return;
    if ([type isEqualToString:NSPasteboardTypeFileURL]) {
        NSURL* url = [NSURL fileURLWithPath:g_appPath isDirectory:YES];
        [item setData:url.dataRepresentation forType:NSPasteboardTypeFileURL];
    }
}

- (NSDragOperation)draggingSession:(NSDraggingSession*)session
    sourceOperationMaskForDraggingContext:(NSDraggingContext)context {
    (void)session;
    (void)context;
    return NSDragOperationCopy;
}

- (void)draggingSession:(NSDraggingSession*)session willBeginAtPoint:(NSPoint)screenPoint {
    (void)session;
    (void)screenPoint;
    self.chrome.hidden = YES;
}

- (void)draggingSession:(NSDraggingSession*)session endedAtPoint:(NSPoint)screenPoint operation:(NSDragOperation)operation {
    (void)session;
    (void)screenPoint;
    (void)operation;
    self.chrome.hidden = NO;
    self.dragStarted = NO;
    self.mouseDownEvent = nil;
}

@end

@interface MFGuideCloser : NSObject
+ (instancetype)shared;
- (void)close:(id)sender;
@end

void moonfall_perm_guide_hide(void);

@implementation MFGuideCloser
+ (instancetype)shared {
    static MFGuideCloser* s;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ s = [MFGuideCloser new]; });
    return s;
}
- (void)close:(id)sender {
    (void)sender;
    moonfall_perm_guide_hide();
}
@end

static NSRect MFAppKitFrameFromCG(CGRect cgFrame) {
    NSArray<NSScreen*>* screens = [NSScreen screens];
    NSScreen* best = nil;
    CGFloat bestArea = 0;
    for (NSScreen* screen in screens) {
        NSNumber* num = screen.deviceDescription[@"NSScreenNumber"];
        if (!num) continue;
        CGDirectDisplayID did = (CGDirectDisplayID)num.unsignedIntValue;
        CGRect bounds = CGDisplayBounds(did);
        CGRect inter = CGRectIntersection(bounds, cgFrame);
        CGFloat area = inter.size.width * inter.size.height;
        if (area > bestArea) {
            bestArea = area;
            best = screen;
        }
    }
    if (!best) {
        return NSMakeRect(cgFrame.origin.x, cgFrame.origin.y, cgFrame.size.width, cgFrame.size.height);
    }
    NSNumber* num = best.deviceDescription[@"NSScreenNumber"];
    CGDirectDisplayID did = (CGDirectDisplayID)num.unsignedIntValue;
    CGRect bounds = CGDisplayBounds(did);
    CGFloat localX = cgFrame.origin.x - bounds.origin.x;
    CGFloat localY = cgFrame.origin.y - bounds.origin.y;
    return NSMakeRect(
        best.frame.origin.x + localX,
        best.frame.origin.y + best.frame.size.height - localY - cgFrame.size.height,
        cgFrame.size.width,
        cgFrame.size.height);
}

// Locate System Settings via Accessibility — NEVER CGWindowListCopyWindowInfo.
// On modern macOS that API prompts Screen Recording (the dialog the user saw).
static BOOL MFFindSettingsFrame(NSRect* outFrame, NSRect* outVisible) {
    NSArray<NSString*>* ids = @[
        @"com.apple.systempreferences",
        @"com.apple.Settings",
        @"com.apple.preference.security",
    ];
    NSRunningApplication* app = nil;
    for (NSString* bid in ids) {
        NSArray<NSRunningApplication*>* apps =
            [NSRunningApplication runningApplicationsWithBundleIdentifier:bid];
        if (apps.count > 0) {
            app = apps.firstObject;
            break;
        }
    }
    if (!app) {
        for (NSRunningApplication* a in [NSWorkspace sharedWorkspace].runningApplications) {
            NSString* n = a.localizedName ?: @"";
            if ([n containsString:@"Ajustes"] || [n containsString:@"Settings"]
                || [n containsString:@"Preferências"] || [n containsString:@"Preferences"]) {
                if ([a.bundleIdentifier containsString:@"apple"]) {
                    app = a;
                    break;
                }
            }
        }
    }
    if (!app) return NO;

    // Without Accessibility we cannot safely read other apps' frames without
    // triggering Screen Recording TCC — fall back to centered placement.
    if (!AXIsProcessTrusted()) return NO;

    AXUIElementRef axApp = AXUIElementCreateApplication(app.processIdentifier);
    if (!axApp) return NO;

    CFTypeRef windowsRef = NULL;
    AXError err = AXUIElementCopyAttributeValue(axApp, kAXWindowsAttribute, &windowsRef);
    CFRelease(axApp);
    if (err != kAXErrorSuccess || !windowsRef) return NO;

    NSArray* windows = CFBridgingRelease(windowsRef);
    NSRect best = NSZeroRect;
    CGFloat bestArea = 0;
    for (id wObj in windows) {
        AXUIElementRef win = (__bridge AXUIElementRef)wObj;
        CFTypeRef posRef = NULL;
        CFTypeRef sizeRef = NULL;
        if (AXUIElementCopyAttributeValue(win, kAXPositionAttribute, &posRef) != kAXErrorSuccess
            || AXUIElementCopyAttributeValue(win, kAXSizeAttribute, &sizeRef) != kAXErrorSuccess) {
            if (posRef) CFRelease(posRef);
            if (sizeRef) CFRelease(sizeRef);
            continue;
        }
        CGPoint pos = CGPointZero;
        CGSize size = CGSizeZero;
        AXValueGetValue((AXValueRef)posRef, kAXValueTypeCGPoint, &pos);
        AXValueGetValue((AXValueRef)sizeRef, kAXValueTypeCGSize, &size);
        CFRelease(posRef);
        CFRelease(sizeRef);
        if (size.width < 320 || size.height < 240) continue;
        // AX position is already in AppKit (bottom-left) coordinates on macOS.
        NSRect frame = NSMakeRect(pos.x, pos.y, size.width, size.height);
        // Some AX builds report top-left; if frame sits above all screens, flip.
        BOOL intersects = NO;
        for (NSScreen* s in [NSScreen screens]) {
            if (NSIntersectsRect(s.frame, frame)) { intersects = YES; break; }
        }
        if (!intersects) {
            NSScreen* main = [NSScreen mainScreen];
            CGFloat flippedY = main.frame.origin.y + main.frame.size.height - pos.y - size.height;
            frame = NSMakeRect(pos.x, flippedY, size.width, size.height);
        }
        CGFloat area = frame.size.width * frame.size.height;
        if (area > bestArea) {
            bestArea = area;
            best = frame;
        }
    }
    if (bestArea <= 0) return NO;

    NSScreen* screen = [NSScreen mainScreen];
    for (NSScreen* s in [NSScreen screens]) {
        if (NSIntersectsRect(s.frame, best)) {
            screen = s;
            break;
        }
    }
    *outFrame = best;
    *outVisible = screen.visibleFrame;
    return YES;
}

static NSPoint MFAnchorOrigin(NSRect settings, NSRect visible, NSSize size) {
    CGFloat sidebar = 170;
    CGFloat contentMinX = settings.origin.x + sidebar;
    CGFloat contentW = MAX(settings.size.width - sidebar, size.width);
    CGFloat preferredX = contentMinX + ((contentW - size.width) / 2.0) - 8;
    CGFloat preferredY = settings.origin.y + 14;
    CGFloat minX = visible.origin.x + 8;
    CGFloat maxX = NSMaxX(visible) - size.width - 8;
    CGFloat minY = visible.origin.y + 8;
    CGFloat maxY = NSMaxY(visible) - size.height - 8;
    return NSMakePoint(
        MIN(MAX(preferredX, minX), maxX),
        MIN(MAX(preferredY, minY), maxY));
}

static void MFPositionPanel(void) {
    if (!g_panel) return;
    NSSize size = NSMakeSize(520, 112);
    NSRect settings, visible;
    NSPoint origin;
    if (MFFindSettingsFrame(&settings, &visible)) {
        origin = MFAnchorOrigin(settings, visible, size);
    } else {
        NSScreen* screen = [NSScreen mainScreen];
        NSRect vf = screen.visibleFrame;
        origin = NSMakePoint(
            vf.origin.x + (vf.size.width - size.width) / 2.0,
            vf.origin.y + 80);
    }
    [g_panel setFrame:NSMakeRect(origin.x, origin.y, size.width, size.height) display:YES];
    [g_panel orderFrontRegardless];
}

static void MFBuildPanelContent(void) {
    if (!g_panel) return;
    NSView* root = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 520, 112)];

    NSVisualEffectView* mat = [[NSVisualEffectView alloc] initWithFrame:root.bounds];
    mat.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    mat.material = NSVisualEffectMaterialPopover;
    mat.blendingMode = NSVisualEffectBlendingModeBehindWindow;
    mat.state = NSVisualEffectStateActive;
    mat.wantsLayer = YES;
    mat.layer.cornerRadius = 18;
    mat.layer.masksToBounds = YES;
    [root addSubview:mat];

    NSView* tint = [[NSView alloc] initWithFrame:mat.bounds];
    tint.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    tint.wantsLayer = YES;
    tint.layer.backgroundColor = [[NSColor windowBackgroundColor] colorWithAlphaComponent:0.72].CGColor;
    [mat addSubview:tint];

    NSImageView* arrow = [[NSImageView alloc] initWithFrame:NSMakeRect(28, 72, 28, 28)];
    if (@available(macOS 11.0, *)) {
        arrow.image = [NSImage imageWithSystemSymbolName:@"arrow.up" accessibilityDescription:nil];
        arrow.symbolConfiguration = [NSImageSymbolConfiguration configurationWithPointSize:26 weight:NSFontWeightBold];
    }
    arrow.contentTintColor = [NSColor colorWithCalibratedRed:0.04 green:0.52 blue:1.0 alpha:1.0];
    [mat addSubview:arrow];

    NSString* permTitle = [g_kind isEqualToString:@"screen"] ? @"Gravação da Tela" : @"Acessibilidade";
    NSString* name = g_appName ?: @"MoonFall";
    NSTextField* titleLabel = [NSTextField labelWithString:
        [NSString stringWithFormat:@"Arraste %@ para a lista acima para permitir %@", name, permTitle]];
    titleLabel.font = [NSFont systemFontOfSize:14 weight:NSFontWeightMedium];
    titleLabel.textColor = [[NSColor labelColor] colorWithAlphaComponent:0.86];
    titleLabel.frame = NSMakeRect(64, 76, 430, 22);
    [mat addSubview:titleLabel];

    NSButton* back = [[NSButton alloc] initWithFrame:NSMakeRect(18, 18, 32, 32)];
    back.bordered = NO;
    back.wantsLayer = YES;
    back.layer.cornerRadius = 16;
    back.layer.backgroundColor = [[NSColor controlBackgroundColor] colorWithAlphaComponent:0.95].CGColor;
    if (@available(macOS 11.0, *)) {
        back.image = [NSImage imageWithSystemSymbolName:@"chevron.left" accessibilityDescription:@"Voltar"];
        back.contentTintColor = [[NSColor labelColor] colorWithAlphaComponent:0.72];
        back.imagePosition = NSImageOnly;
    } else {
        back.title = @"‹";
    }
    back.target = [MFGuideCloser shared];
    back.action = @selector(close:);
    [mat addSubview:back];

    MFDragRow* row = [[MFDragRow alloc] initWithFrame:NSMakeRect(64, 16, 430, 44)];
    row.iconView.image = g_appIcon ?: [[NSWorkspace sharedWorkspace] iconForFile:g_appPath ?: @"/"];
    row.nameLabel.stringValue = name;
    [mat addSubview:row];

    g_panel.contentView = root;
}

void moonfall_perm_guide_hide(void) {
    [g_timer invalidate];
    g_timer = nil;
    [g_panel orderOut:nil];
    moonfall_soft_cursor_set_suppressed(0);
}

void moonfall_perm_guide_tick(void) {
    if (!g_panel || !g_panel.isVisible) return;
    // Once the OS grant sticks for this process, dismiss the guide.
    if ([g_kind isEqualToString:@"accessibility"] && AXIsProcessTrusted()) {
        moonfall_perm_guide_hide();
        return;
    }
    if ([g_kind isEqualToString:@"screen"]) {
        if (@available(macOS 10.15, *)) {
            if (CGPreflightScreenCaptureAccess()) {
                moonfall_perm_guide_hide();
                return;
            }
        }
    }
    MFPositionPanel();
}

void moonfall_perm_guide_show(const char* kind_c, const char* app_path_c, const char* app_name_c) {
    NSString* kind = kind_c ? [NSString stringWithUTF8String:kind_c] : @"accessibility";
    NSString* path = app_path_c ? [NSString stringWithUTF8String:app_path_c] : nil;
    NSString* name = app_name_c ? [NSString stringWithUTF8String:app_name_c] : @"MoonFall";
    if (!path || path.length == 0) {
        path = [[NSBundle mainBundle] bundlePath];
    }

    dispatch_async(dispatch_get_main_queue(), ^{
        g_kind = kind;
        g_appPath = path;
        g_appName = name;
        // Prefer bundled art (avoids Dock/NSWorkspace icon cache of the old black plate).
        g_appIcon = nil;
        NSString* resIcon = [[NSBundle mainBundle] pathForResource:@"AppIcon" ofType:@"icns"];
        if (!resIcon) resIcon = [[NSBundle mainBundle] pathForResource:@"icon" ofType:@"png"];
        if (!resIcon) {
            NSString* png = [[NSBundle mainBundle] pathForResource:@"AppIcon" ofType:@"png"];
            resIcon = png;
        }
        if (resIcon) {
            g_appIcon = [[NSImage alloc] initWithContentsOfFile:resIcon];
        }
        if (!g_appIcon) {
            g_appIcon = [[NSWorkspace sharedWorkspace] iconForFile:path];
        }
        [g_appIcon setSize:NSMakeSize(64, 64)];

        // Never prompt the system TCC dialog — Grok Build style is open
        // System Settings + floating drag-to-allow row only.
        NSString* pane = [kind isEqualToString:@"screen"] ? @"Privacy_ScreenCapture" : @"Privacy_Accessibility";
        NSArray* urls = @[
            [NSString stringWithFormat:@"x-apple.systempreferences:com.apple.preference.security?%@", pane],
            [NSString stringWithFormat:@"x-apple.systempreferences:com.apple.Settings.PrivacySecurity.extension?%@", pane],
        ];
        for (NSString* u in urls) {
            NSURL* url = [NSURL URLWithString:u];
            if (url) [[NSWorkspace sharedWorkspace] openURL:url];
        }

        if (!g_panel) {
            g_panel = [[MFPassivePanel alloc]
                initWithContentRect:NSMakeRect(0, 0, 520, 112)
                          styleMask:(NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel)
                            backing:NSBackingStoreBuffered
                              defer:NO];
            g_panel.opaque = NO;
            g_panel.backgroundColor = [NSColor clearColor];
            // Above soft_cursor (ScreenSaver) so the row receives mouseDown.
            g_panel.level = NSScreenSaverWindowLevel + 1;
            g_panel.hasShadow = YES;
            g_panel.hidesOnDeactivate = NO;
            g_panel.ignoresMouseEvents = NO;
            g_panel.becomesKeyOnlyIfNeeded = YES;
            g_panel.collectionBehavior =
                NSWindowCollectionBehaviorCanJoinAllSpaces |
                NSWindowCollectionBehaviorStationary |
                NSWindowCollectionBehaviorIgnoresCycle |
                NSWindowCollectionBehaviorFullScreenAuxiliary;
            g_panel.animationBehavior = NSWindowAnimationBehaviorNone;
        }
        g_panel.level = NSScreenSaverWindowLevel + 1;
        g_panel.ignoresMouseEvents = NO;
        if ([g_panel isKindOfClass:[MFPassivePanel class]]) {
            ((MFPassivePanel*)g_panel).allowKeyForDrag = YES;
        }
        moonfall_soft_cursor_set_suppressed(1);

        MFBuildPanelContent();
        MFPositionPanel();
        [g_panel makeKeyAndOrderFront:nil];

        [g_timer invalidate];
        g_timer = [NSTimer scheduledTimerWithTimeInterval:0.18
                                                  repeats:YES
                                                    block:^(__unused NSTimer* t) {
            MFPositionPanel();
        }];
        [[NSRunLoop mainRunLoop] addTimer:g_timer forMode:NSRunLoopCommonModes];

        g_panel.alphaValue = 0.0;
        [g_panel orderFrontRegardless];
        [NSAnimationContext runAnimationGroup:^(NSAnimationContext* ctx) {
            ctx.duration = 0.35;
            g_panel.animator.alphaValue = 1.0;
        } completionHandler:nil];
    });
}

// Freefall / SwiftUI-style tray popover — native materials, continuous corners.

#import <AppKit/AppKit.h>
#import <AudioToolbox/AudioToolbox.h>
#import <QuartzCore/QuartzCore.h>

extern void UIApp_ShowWindowG(void);
extern void UIApp_HideWindowG(void);

static NSStatusItem* g_item = nil;
static NSMenu* g_rightMenu = nil;
static NSPanel* g_pop = nil;
static BOOL g_popShown = NO;
static SystemSoundID g_clickSound = 0;

static NSTextField* g_statusLabel = nil;
static NSTextField* g_brainLabel = nil;
static NSTextField* g_promptField = nil;
static NSSegmentedControl* g_modes = nil;
static NSButton* g_micBtn = nil;

static void (*g_on_popover)(int shown) = NULL;
static void (*g_on_mode)(const char* mode) = NULL;
static void (*g_on_send)(const char* text) = NULL;
static void (*g_on_talk)(int down) = NULL;
static void (*g_on_settings)(void) = NULL;
static void (*g_on_restart)(void) = NULL;
static void (*g_on_quit)(void) = NULL;
static void (*g_on_toggle)(int shown) = NULL;

@interface MFTrayPanel : NSPanel
@end
@implementation MFTrayPanel
- (BOOL)canBecomeKeyWindow { return YES; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

@interface MFTrayTarget : NSObject <NSWindowDelegate, NSTextFieldDelegate>
- (void)trayClicked:(id)sender;
- (void)showPopover;
- (void)hidePopover;
- (void)modeChanged:(id)sender;
- (void)send:(id)sender;
- (void)mic:(id)sender;
- (void)settings:(id)sender;
- (void)restart:(id)sender;
- (void)openMain:(id)sender;
- (void)quit:(id)sender;
@end

static MFTrayTarget* g_target = nil;

static void MFPlayClick(void) {
    if (g_clickSound) AudioServicesPlaySystemSound(g_clickSound);
}

static NSString* MFModeAt(NSInteger idx) {
    switch (idx) {
        case 1: return @"guide";
        case 2: return @"drive";
        default: return @"dry-run";
    }
}

static NSInteger MFIndexForMode(NSString* mode) {
    if ([mode isEqualToString:@"guide"]) return 1;
    if ([mode isEqualToString:@"drive"]) return 2;
    return 0;
}

static void MFRound(NSView* v, CGFloat r) {
    v.wantsLayer = YES;
    v.layer.cornerRadius = r;
    if (@available(macOS 11.0, *)) {
        v.layer.cornerCurve = kCACornerCurveContinuous;
    }
    v.layer.masksToBounds = YES;
}

static NSTextField* MFLabel(NSString* text, CGFloat size, NSColor* color, NSFontWeight weight) {
    NSTextField* t = [NSTextField labelWithString:text ?: @""];
    t.font = [NSFont systemFontOfSize:size weight:weight];
    t.textColor = color;
    t.drawsBackground = NO;
    t.bordered = NO;
    t.editable = NO;
    t.selectable = NO;
    t.lineBreakMode = NSLineBreakByTruncatingTail;
    t.translatesAutoresizingMaskIntoConstraints = NO;
    return t;
}

static NSImage* MFSymbol(NSString* name, CGFloat pt, NSFontWeight w) {
    if (@available(macOS 11.0, *)) {
        NSImage* img = [NSImage imageWithSystemSymbolName:name accessibilityDescription:nil];
        return [img imageWithSymbolConfiguration:
            [NSImageSymbolConfiguration configurationWithPointSize:pt weight:w]];
    }
    return nil;
}

static NSButton* MFIconBtn(NSString* symbol, CGFloat pt, SEL action, NSColor* tint) {
    NSButton* b = [NSButton buttonWithImage:MFSymbol(symbol, pt, NSFontWeightMedium)
                                     target:g_target
                                     action:action];
    b.translatesAutoresizingMaskIntoConstraints = NO;
    b.bordered = NO;
    b.contentTintColor = tint ?: [NSColor secondaryLabelColor];
    b.focusRingType = NSFocusRingTypeNone;
    return b;
}

static NSButton* MFPlainLink(NSString* title, SEL action) {
    NSButton* b = [[NSButton alloc] initWithFrame:NSZeroRect];
    b.translatesAutoresizingMaskIntoConstraints = NO;
    b.bordered = NO;
    b.title = title;
    b.font = [NSFont systemFontOfSize:12 weight:NSFontWeightMedium];
    b.contentTintColor = [NSColor secondaryLabelColor];
    b.target = g_target;
    b.action = action;
    b.focusRingType = NSFocusRingTypeNone;
    return b;
}

static NSView* MFKeycap(NSString* title) {
    NSView* box = [[NSView alloc] initWithFrame:NSZeroRect];
    box.translatesAutoresizingMaskIntoConstraints = NO;
    MFRound(box, 5);
    box.layer.backgroundColor = [[NSColor labelColor] colorWithAlphaComponent:0.08].CGColor;
    box.layer.borderWidth = 0.5;
    box.layer.borderColor = [[NSColor labelColor] colorWithAlphaComponent:0.12].CGColor;

    NSTextField* t = MFLabel(title, 10, [NSColor secondaryLabelColor], NSFontWeightSemibold);
    t.alignment = NSTextAlignmentCenter;
    [box addSubview:t];
    [NSLayoutConstraint activateConstraints:@[
        [box.widthAnchor constraintGreaterThanOrEqualToConstant:46],
        [box.heightAnchor constraintEqualToConstant:18],
        [t.centerXAnchor constraintEqualToAnchor:box.centerXAnchor],
        [t.centerYAnchor constraintEqualToAnchor:box.centerYAnchor],
        [t.leadingAnchor constraintEqualToAnchor:box.leadingAnchor constant:6],
        [t.trailingAnchor constraintEqualToAnchor:box.trailingAnchor constant:-6],
    ]];
    return box;
}

static void MFBuildPopover(void) {
    if (g_pop) return;
    const CGFloat W = 352;
    const CGFloat H = 292;

    g_pop = [[MFTrayPanel alloc] initWithContentRect:NSMakeRect(0, 0, W, H)
                                           styleMask:NSWindowStyleMaskBorderless
                                             backing:NSBackingStoreBuffered
                                               defer:NO];
    g_pop.opaque = NO;
    g_pop.backgroundColor = [NSColor clearColor];
    g_pop.hasShadow = YES;
    g_pop.level = NSStatusWindowLevel + 1;
    g_pop.hidesOnDeactivate = NO;
    g_pop.becomesKeyOnlyIfNeeded = NO;
    g_pop.movableByWindowBackground = YES;
    g_pop.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces
        | NSWindowCollectionBehaviorFullScreenAuxiliary
        | NSWindowCollectionBehaviorTransient;
    g_pop.delegate = g_target;

    NSVisualEffectView* fx = [[NSVisualEffectView alloc] initWithFrame:NSMakeRect(0, 0, W, H)];
    fx.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    if (@available(macOS 10.14, *)) {
        fx.material = NSVisualEffectMaterialPopover;
    } else {
        fx.material = NSVisualEffectMaterialMenu;
    }
    fx.blendingMode = NSVisualEffectBlendingModeBehindWindow;
    fx.state = NSVisualEffectStateActive;
    MFRound(fx, 16);
    // Subtle hairline like SwiftUI .strokeBorder
    fx.layer.borderWidth = 0.5;
    fx.layer.borderColor = [[NSColor labelColor] colorWithAlphaComponent:0.12].CGColor;
    g_pop.contentView = fx;

    NSView* root = [[NSView alloc] initWithFrame:fx.bounds];
    root.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    [fx addSubview:root];

    // Header
    NSImageView* icon = [[NSImageView alloc] initWithFrame:NSZeroRect];
    icon.translatesAutoresizingMaskIntoConstraints = NO;
    icon.image = MFSymbol(@"moon.fill", 14, NSFontWeightSemibold);
    icon.contentTintColor = [NSColor labelColor];
    [root addSubview:icon];

    NSTextField* title = MFLabel(@"MoonFall", 15, [NSColor labelColor], NSFontWeightSemibold);
    [root addSubview:title];

    g_statusLabel = MFLabel(@"Pronto", 11, [NSColor secondaryLabelColor], NSFontWeightRegular);
    [root addSubview:g_statusLabel];

    NSView* gearPad = [[NSView alloc] initWithFrame:NSZeroRect];
    gearPad.translatesAutoresizingMaskIntoConstraints = NO;
    MFRound(gearPad, 8);
    gearPad.layer.backgroundColor = [[NSColor labelColor] colorWithAlphaComponent:0.06].CGColor;
    [root addSubview:gearPad];
    NSButton* gear = MFIconBtn(@"gearshape", 12, @selector(settings:), [NSColor secondaryLabelColor]);
    [gearPad addSubview:gear];

    g_brainLabel = MFLabel(@"brain…", 11, [NSColor tertiaryLabelColor], NSFontWeightRegular);
    [root addSubview:g_brainLabel];

    NSButton* retry = MFPlainLink(@"Retry", @selector(restart:));
    [root addSubview:retry];

    // Input card — SwiftUI TextField style
    NSView* card = [[NSView alloc] initWithFrame:NSZeroRect];
    card.translatesAutoresizingMaskIntoConstraints = NO;
    MFRound(card, 12);
    card.layer.backgroundColor = [[NSColor labelColor] colorWithAlphaComponent:0.07].CGColor;
    card.layer.borderWidth = 0.5;
    card.layer.borderColor = [[NSColor labelColor] colorWithAlphaComponent:0.10].CGColor;
    [root addSubview:card];

    g_micBtn = MFIconBtn(@"mic.fill", 11, @selector(mic:), [NSColor whiteColor]);
    MFRound(g_micBtn, 15);
    g_micBtn.layer.backgroundColor =
        [NSColor colorWithCalibratedRed:0.98 green:0.42 blue:0.22 alpha:1].CGColor;
    [card addSubview:g_micBtn];

    g_promptField = [[NSTextField alloc] initWithFrame:NSZeroRect];
    g_promptField.translatesAutoresizingMaskIntoConstraints = NO;
    g_promptField.placeholderString = @"Peça ao MoonFall para fazer algo…";
    g_promptField.font = [NSFont systemFontOfSize:13 weight:NSFontWeightRegular];
    g_promptField.textColor = [NSColor labelColor];
    g_promptField.backgroundColor = [NSColor clearColor];
    g_promptField.drawsBackground = NO;
    g_promptField.bordered = NO;
    g_promptField.focusRingType = NSFocusRingTypeNone;
    g_promptField.editable = YES;
    g_promptField.selectable = YES;
    g_promptField.delegate = g_target;
    g_promptField.cell.wraps = NO;
    g_promptField.cell.scrollable = YES;
    g_promptField.cell.usesSingleLineMode = YES;
    [card addSubview:g_promptField];

    NSButton* send = MFIconBtn(@"arrow.up.circle.fill", 18, @selector(send:), [NSColor controlAccentColor]);
    [card addSubview:send];

    // Hint row with keycap
    NSTextField* hintL = MFLabel(@"Segure", 11, [NSColor tertiaryLabelColor], NSFontWeightRegular);
    NSView* keycap = MFKeycap(@"⌃Space");
    NSTextField* hintR = MFLabel(@"para falar de qualquer app", 11, [NSColor tertiaryLabelColor], NSFontWeightRegular);
    [root addSubview:hintL];
    [root addSubview:keycap];
    [root addSubview:hintR];

    // Modes
    NSTextField* modo = MFLabel(@"MODO", 10, [NSColor tertiaryLabelColor], NSFontWeightSemibold);
    [root addSubview:modo];

    g_modes = [NSSegmentedControl segmentedControlWithLabels:@[ @"Dry-run", @"Guide", @"Drive" ]
                                                trackingMode:NSSegmentSwitchTrackingSelectOne
                                                      target:g_target
                                                      action:@selector(modeChanged:)];
    g_modes.translatesAutoresizingMaskIntoConstraints = NO;
    g_modes.selectedSegment = 0;
    g_modes.segmentStyle = NSSegmentStyleRounded;
    g_modes.controlSize = NSControlSizeRegular;
    if (@available(macOS 11.0, *)) {
        g_modes.selectedSegmentBezelColor = [NSColor controlAccentColor];
    }
    [root addSubview:g_modes];

    // Divider
    NSView* divider = [[NSView alloc] initWithFrame:NSZeroRect];
    divider.translatesAutoresizingMaskIntoConstraints = NO;
    divider.wantsLayer = YES;
    divider.layer.backgroundColor = [[NSColor separatorColor] colorWithAlphaComponent:0.55].CGColor;
    [root addSubview:divider];

    NSButton* hist = MFPlainLink(@"Histórico", @selector(openMain:));
    NSButton* adj = MFPlainLink(@"Ajustes", @selector(settings:));
    NSButton* sair = MFPlainLink(@"Sair", @selector(quit:));
    [root addSubview:hist];
    [root addSubview:adj];
    [root addSubview:sair];

    [NSLayoutConstraint activateConstraints:@[
        [icon.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:16],
        [icon.topAnchor constraintEqualToAnchor:root.topAnchor constant:16],
        [icon.widthAnchor constraintEqualToConstant:18],
        [icon.heightAnchor constraintEqualToConstant:18],

        [title.leadingAnchor constraintEqualToAnchor:icon.trailingAnchor constant:8],
        [title.centerYAnchor constraintEqualToAnchor:icon.centerYAnchor constant:-7],

        [g_statusLabel.leadingAnchor constraintEqualToAnchor:title.leadingAnchor],
        [g_statusLabel.topAnchor constraintEqualToAnchor:title.bottomAnchor constant:1],
        [g_statusLabel.trailingAnchor constraintLessThanOrEqualToAnchor:gearPad.leadingAnchor constant:-8],

        [gearPad.trailingAnchor constraintEqualToAnchor:root.trailingAnchor constant:-14],
        [gearPad.centerYAnchor constraintEqualToAnchor:icon.centerYAnchor],
        [gearPad.widthAnchor constraintEqualToConstant:30],
        [gearPad.heightAnchor constraintEqualToConstant:30],
        [gear.centerXAnchor constraintEqualToAnchor:gearPad.centerXAnchor],
        [gear.centerYAnchor constraintEqualToAnchor:gearPad.centerYAnchor],
        [gear.widthAnchor constraintEqualToConstant:30],
        [gear.heightAnchor constraintEqualToConstant:30],

        [g_brainLabel.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:16],
        [g_brainLabel.topAnchor constraintEqualToAnchor:g_statusLabel.bottomAnchor constant:12],
        [g_brainLabel.trailingAnchor constraintLessThanOrEqualToAnchor:retry.leadingAnchor constant:-8],

        [retry.trailingAnchor constraintEqualToAnchor:root.trailingAnchor constant:-14],
        [retry.centerYAnchor constraintEqualToAnchor:g_brainLabel.centerYAnchor],

        [card.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:14],
        [card.trailingAnchor constraintEqualToAnchor:root.trailingAnchor constant:-14],
        [card.topAnchor constraintEqualToAnchor:g_brainLabel.bottomAnchor constant:12],
        [card.heightAnchor constraintEqualToConstant:44],

        [g_micBtn.leadingAnchor constraintEqualToAnchor:card.leadingAnchor constant:8],
        [g_micBtn.centerYAnchor constraintEqualToAnchor:card.centerYAnchor],
        [g_micBtn.widthAnchor constraintEqualToConstant:30],
        [g_micBtn.heightAnchor constraintEqualToConstant:30],

        [send.trailingAnchor constraintEqualToAnchor:card.trailingAnchor constant:-8],
        [send.centerYAnchor constraintEqualToAnchor:card.centerYAnchor],
        [send.widthAnchor constraintEqualToConstant:28],
        [send.heightAnchor constraintEqualToConstant:28],

        [g_promptField.leadingAnchor constraintEqualToAnchor:g_micBtn.trailingAnchor constant:8],
        [g_promptField.trailingAnchor constraintEqualToAnchor:send.leadingAnchor constant:-6],
        [g_promptField.centerYAnchor constraintEqualToAnchor:card.centerYAnchor],
        [g_promptField.heightAnchor constraintEqualToConstant:22],

        [hintL.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:16],
        [hintL.topAnchor constraintEqualToAnchor:card.bottomAnchor constant:10],
        [keycap.leadingAnchor constraintEqualToAnchor:hintL.trailingAnchor constant:6],
        [keycap.centerYAnchor constraintEqualToAnchor:hintL.centerYAnchor],
        [hintR.leadingAnchor constraintEqualToAnchor:keycap.trailingAnchor constant:6],
        [hintR.centerYAnchor constraintEqualToAnchor:hintL.centerYAnchor],
        [hintR.trailingAnchor constraintLessThanOrEqualToAnchor:root.trailingAnchor constant:-14],

        [modo.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:16],
        [modo.topAnchor constraintEqualToAnchor:hintL.bottomAnchor constant:14],

        [g_modes.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:14],
        [g_modes.trailingAnchor constraintEqualToAnchor:root.trailingAnchor constant:-14],
        [g_modes.topAnchor constraintEqualToAnchor:modo.bottomAnchor constant:6],
        [g_modes.heightAnchor constraintEqualToConstant:28],

        [divider.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:14],
        [divider.trailingAnchor constraintEqualToAnchor:root.trailingAnchor constant:-14],
        [divider.topAnchor constraintEqualToAnchor:g_modes.bottomAnchor constant:14],
        [divider.heightAnchor constraintEqualToConstant:1],

        [hist.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:14],
        [hist.topAnchor constraintEqualToAnchor:divider.bottomAnchor constant:10],
        [adj.leadingAnchor constraintEqualToAnchor:hist.trailingAnchor constant:16],
        [adj.centerYAnchor constraintEqualToAnchor:hist.centerYAnchor],
        [sair.trailingAnchor constraintEqualToAnchor:root.trailingAnchor constant:-14],
        [sair.centerYAnchor constraintEqualToAnchor:hist.centerYAnchor],
    ]];
}

static void MFPositionPopover(void) {
    if (!g_pop || !g_item.button.window) return;
    NSRect btn = [g_item.button.window convertRectToScreen:g_item.button.bounds];
    NSSize sz = g_pop.frame.size;
    CGFloat x = NSMidX(btn) - sz.width * 0.5;
    CGFloat y = btn.origin.y - sz.height - 8;
    NSScreen* screen = g_item.button.window.screen ?: NSScreen.mainScreen;
    NSRect vis = screen.visibleFrame;
    if (x < vis.origin.x + 6) x = vis.origin.x + 6;
    if (x + sz.width > NSMaxX(vis) - 6) x = NSMaxX(vis) - sz.width - 6;
    if (y < vis.origin.y + 6) y = vis.origin.y + 6;
    [g_pop setFrame:NSMakeRect(x, y, sz.width, sz.height) display:YES];
}

@implementation MFTrayTarget
- (void)trayClicked:(id)sender {
    (void)sender;
    NSEvent* e = [NSApp currentEvent];
    BOOL right = (e.type == NSEventTypeRightMouseUp)
        || (e.type == NSEventTypeRightMouseDown)
        || ((e.modifierFlags & NSEventModifierFlagControl) != 0);
    if (right) {
        if (g_item && g_rightMenu && g_item.button) {
            NSPoint p = NSMakePoint(0, NSMaxY(g_item.button.bounds) + 2);
            [g_rightMenu popUpMenuPositioningItem:nil atLocation:p inView:g_item.button];
        }
        return;
    }
    MFPlayClick();
    if (g_popShown) [self hidePopover];
    else [self showPopover];
}
- (void)showPopover {
    MFBuildPopover();
    MFPositionPopover();
    g_pop.alphaValue = 0;
    [NSApp activateIgnoringOtherApps:YES];
    [g_pop makeKeyAndOrderFront:nil];
    [g_pop makeFirstResponder:g_promptField];
    dispatch_async(dispatch_get_main_queue(), ^{
        [g_pop makeKeyWindow];
        [g_pop makeFirstResponder:g_promptField];
    });
    [NSAnimationContext runAnimationGroup:^(NSAnimationContext* ctx) {
        ctx.duration = 0.14;
        g_pop.animator.alphaValue = 1;
    } completionHandler:nil];
    g_popShown = YES;
    if (g_on_popover) g_on_popover(1);
    if (g_on_toggle) g_on_toggle(1);
}
- (void)hidePopover {
    if (!g_pop) return;
    [g_pop orderOut:nil];
    g_popShown = NO;
    if (g_on_popover) g_on_popover(0);
    if (g_on_toggle) g_on_toggle(0);
}
- (void)windowDidResignKey:(NSNotification*)n { (void)n; }
- (BOOL)control:(NSControl*)control textView:(NSTextView*)textView doCommandBySelector:(SEL)commandSelector {
    (void)control;
    (void)textView;
    if (commandSelector == @selector(insertNewline:)) {
        [self send:nil];
        return YES;
    }
    return NO;
}
- (void)modeChanged:(id)sender {
    (void)sender;
    NSString* mode = MFModeAt(g_modes.selectedSegment);
    g_statusLabel.stringValue = [NSString stringWithFormat:@"Modo · %@", mode];
    if (g_on_mode) g_on_mode(mode.UTF8String);
}
- (void)send:(id)sender {
    (void)sender;
    NSString* raw = g_promptField.stringValue ?: @"";
    NSString* text = [raw stringByTrimmingCharactersInSet:
        [NSCharacterSet whitespaceAndNewlineCharacterSet]];
    if (text.length == 0) {
        g_statusLabel.stringValue = @"Digite um pedido primeiro";
        return;
    }
    MFPlayClick();
    g_statusLabel.stringValue = @"Enviando…";
    if (g_on_send) g_on_send(text.UTF8String);
}
- (void)mic:(id)sender {
    (void)sender;
    MFPlayClick();
    g_statusLabel.stringValue = @"Ouvindo… (^Space)";
    if (g_on_talk) g_on_talk(1);
}
- (void)settings:(id)sender {
    (void)sender;
    [self hidePopover];
    UIApp_ShowWindowG();
    if (g_on_settings) g_on_settings();
}
- (void)restart:(id)sender {
    (void)sender;
    MFPlayClick();
    if (g_on_restart) g_on_restart();
    g_statusLabel.stringValue = @"Reiniciando brain…";
}
- (void)openMain:(id)sender {
    (void)sender;
    [self hidePopover];
    UIApp_ShowWindowG();
}
- (void)quit:(id)sender {
    (void)sender;
    if (g_on_quit) g_on_quit();
    else [NSApp terminate:nil];
}
@end

void moonfall_tray_start(const char* icon_path, const char* click_wav) {
    @autoreleasepool {
        if (!g_target) g_target = [MFTrayTarget new];
        if (g_clickSound) {
            AudioServicesDisposeSystemSoundID(g_clickSound);
            g_clickSound = 0;
        }
        if (click_wav && click_wav[0]) {
            CFURLRef url = CFURLCreateFromFileSystemRepresentation(
                NULL, (const UInt8*)click_wav, (CFIndex)strlen(click_wav), false);
            if (url) {
                AudioServicesCreateSystemSoundID(url, &g_clickSound);
                CFRelease(url);
            }
        }

        if (!g_item) {
            g_item = [[NSStatusBar systemStatusBar]
                statusItemWithLength:NSSquareStatusItemLength];
        }
        NSImage* img = nil;
        if (icon_path && icon_path[0]) {
            img = [[NSImage alloc] initWithContentsOfFile:
                [NSString stringWithUTF8String:icon_path]];
        }
        if (!img) img = MFSymbol(@"moon.fill", 14, NSFontWeightMedium);
        if (img) {
            img.template = YES;
            img.size = NSMakeSize(18, 18);
            g_item.button.image = img;
            g_item.button.imageScaling = NSImageScaleProportionallyDown;
        }
        g_item.button.toolTip = @"MoonFall";
        g_item.button.target = g_target;
        g_item.button.action = @selector(trayClicked:);
        [g_item.button sendActionOn:(NSEventMaskLeftMouseUp | NSEventMaskRightMouseUp)];
        g_item.menu = nil;

        if (!g_rightMenu) {
            g_rightMenu = [[NSMenu alloc] initWithTitle:@"MoonFall"];
            NSMenuItem* openI = [[NSMenuItem alloc] initWithTitle:@"Abrir janela"
                                                           action:@selector(openMain:)
                                                    keyEquivalent:@""];
            openI.target = g_target;
            [g_rightMenu addItem:openI];
            [g_rightMenu addItem:[NSMenuItem separatorItem]];
            NSMenuItem* quitI = [[NSMenuItem alloc] initWithTitle:@"Sair"
                                                           action:@selector(quit:)
                                                    keyEquivalent:@"q"];
            quitI.target = g_target;
            [g_rightMenu addItem:quitI];
        }

        g_pop = nil;
        g_promptField = nil;
        g_statusLabel = nil;
        g_brainLabel = nil;
        g_modes = nil;
        g_micBtn = nil;
        g_popShown = NO;
    }
}

void moonfall_tray_set_callbacks(void (*on_toggle)(int), void (*on_restart)(void),
                                 void (*on_quit)(void)) {
    g_on_toggle = on_toggle;
    g_on_restart = on_restart;
    g_on_quit = on_quit;
}

void moonfall_tray_set_rich_callbacks(
    void (*on_mode)(const char*),
    void (*on_send)(const char*),
    void (*on_talk)(int),
    void (*on_settings)(void)) {
    g_on_mode = on_mode;
    g_on_send = on_send;
    g_on_talk = on_talk;
    g_on_settings = on_settings;
}

void moonfall_tray_set_visible(int visible) {
    if (visible) [g_target showPopover];
    else [g_target hidePopover];
}

void moonfall_tray_set_status(const char* status) {
    NSString* s = status ? [NSString stringWithUTF8String:status] : @"";
    dispatch_async(dispatch_get_main_queue(), ^{
        if (g_statusLabel) g_statusLabel.stringValue = s;
    });
}

void moonfall_tray_set_brain(const char* brain) {
    NSString* s = brain ? [NSString stringWithUTF8String:brain] : @"";
    dispatch_async(dispatch_get_main_queue(), ^{
        if (g_brainLabel) g_brainLabel.stringValue = s;
    });
}

void moonfall_tray_set_mode(const char* mode) {
    NSString* m = mode ? [NSString stringWithUTF8String:mode] : @"dry-run";
    dispatch_async(dispatch_get_main_queue(), ^{
        if (g_modes) g_modes.selectedSegment = MFIndexForMode(m);
    });
}

void moonfall_tray_stop(void) {
    @autoreleasepool {
        [g_pop orderOut:nil];
        g_pop = nil;
        if (g_item) {
            g_item.menu = nil;
            [[NSStatusBar systemStatusBar] removeStatusItem:g_item];
            g_item = nil;
        }
        if (g_clickSound) {
            AudioServicesDisposeSystemSoundID(g_clickSound);
            g_clickSound = 0;
        }
        g_rightMenu = nil;
        g_popShown = NO;
        g_promptField = nil;
        g_statusLabel = nil;
        g_brainLabel = nil;
        g_modes = nil;
        g_micBtn = nil;
    }
}

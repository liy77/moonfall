// Soft pointer — Grok Build agent-chrome rainbow (cyan→blue→violet→pink)
// as a soft neon outline + bloom around a white arrow body.

#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <QuartzCore/QuartzCore.h>
#import <CoreVideo/CoreVideo.h>

static NSPanel* g_panel = nil;
static NSView* g_draw = nil;
static id g_localMonitor = nil;
static id g_globalMonitor = nil;
static CVDisplayLinkRef g_link = nil;
static CGFloat g_hotX = 10;
static CGFloat g_hotY = 10;
static BOOL g_active = NO;
static BOOL g_suppressed = NO;
static CGFloat g_scale = 1.0;
// Outer bloom ~16px; tip sits well inside so the rim isn't clipped.
static const CGFloat kPad = 28.0;
static const CGFloat kTipInset = 8.0; // tip offset inside the pad box

// Agent-chrome palette (matches Grok Build / Cursor computer-use rim).
static NSColor* MFAgentColor(CGFloat t, CGFloat alpha) {
    static const CGFloat stops[][3] = {
        {0.24, 0.86, 0.98}, // cyan
        {0.24, 0.48, 0.98}, // blue
        {0.60, 0.36, 0.96}, // violet
        {0.94, 0.31, 0.60}, // magenta
        {0.98, 0.55, 0.78}, // soft pink
        {0.24, 0.86, 0.98}, // loop
    };
    const NSInteger nStops = 5;
    t = fmod(t, 1.0);
    if (t < 0) t += 1.0;
    CGFloat x = t * (CGFloat)nStops;
    NSInteger i = (NSInteger)floor(x) % nStops;
    CGFloat f = x - floor(x);
    NSInteger j = (i == nStops - 1) ? nStops : (i + 1);
    CGFloat r = stops[i][0] + (stops[j][0] - stops[i][0]) * f;
    CGFloat g = stops[i][1] + (stops[j][1] - stops[i][1]) * f;
    CGFloat b = stops[i][2] + (stops[j][2] - stops[i][2]) * f;
    return [NSColor colorWithCalibratedRed:r green:g blue:b alpha:alpha];
}

// Build an ordered ring of points, ALWAYS closing back to the tip.
static void MFCollectRing(NSBezierPath* flat, NSPoint** outPts, NSInteger* outCount) {
    NSInteger n = flat.elementCount;
    NSPoint* buf = (NSPoint*)calloc((size_t)(n + 2), sizeof(NSPoint));
    NSInteger count = 0;
    NSPoint first = NSZeroPoint;
    BOOL haveFirst = NO;
    NSPoint pts[3];
    for (NSInteger i = 0; i < n; i++) {
        NSBezierPathElement el = [flat elementAtIndex:i associatedPoints:pts];
        if (el == NSBezierPathElementMoveTo) {
            if (count > 0 && haveFirst) {
                // close previous subpath
                if (count == 0 || !(buf[count - 1].x == first.x && buf[count - 1].y == first.y)) {
                    buf[count++] = first;
                }
            }
            first = pts[0];
            haveFirst = YES;
            buf[count++] = pts[0];
        } else if (el == NSBezierPathElementClosePath) {
            if (haveFirst && count > 0) {
                if (!(buf[count - 1].x == first.x && buf[count - 1].y == first.y)) {
                    buf[count++] = first;
                }
            }
        } else {
            // LineTo / CurveTo flattened → point 0
            buf[count++] = pts[0];
        }
    }
    if (haveFirst && count > 0) {
        if (!(buf[count - 1].x == first.x && buf[count - 1].y == first.y)) {
            buf[count++] = first;
        }
    }
    *outPts = buf;
    *outCount = count;
}

static void MFStrokeRainbow(NSBezierPath* flat, CGFloat base, CGFloat width, CGFloat alpha, CGFloat s) {
    NSPoint* ring = NULL;
    NSInteger count = 0;
    MFCollectRing(flat, &ring, &count);
    if (!ring || count < 2) {
        free(ring);
        return;
    }

    // Subdivide so long edges (esp. tip→base) get continuous hue.
    const CGFloat stepPx = 2.0 * s;
    // Estimate capacity.
    NSInteger cap = count * 8;
    NSPoint* dense = (NSPoint*)malloc(sizeof(NSPoint) * (size_t)cap);
    NSInteger dcount = 0;
    for (NSInteger i = 0; i < count - 1; i++) {
        NSPoint a = ring[i];
        NSPoint b = ring[i + 1];
        CGFloat dx = b.x - a.x;
        CGFloat dy = b.y - a.y;
        CGFloat len = hypot(dx, dy);
        NSInteger parts = (NSInteger)ceil(len / stepPx);
        if (parts < 1) parts = 1;
        for (NSInteger p = 0; p < parts; p++) {
            if (dcount >= cap) {
                cap *= 2;
                dense = (NSPoint*)realloc(dense, sizeof(NSPoint) * (size_t)cap);
            }
            CGFloat t = (CGFloat)p / (CGFloat)parts;
            dense[dcount++] = NSMakePoint(a.x + dx * t, a.y + dy * t);
        }
    }
    // Final tip point.
    if (dcount >= cap) {
        cap++;
        dense = (NSPoint*)realloc(dense, sizeof(NSPoint) * (size_t)cap);
    }
    dense[dcount++] = ring[count - 1];
    free(ring);

    NSInteger segs = dcount - 1;
    if (segs < 1) {
        free(dense);
        return;
    }
    for (NSInteger i = 0; i < segs; i++) {
        CGFloat hueT = fmod(base + (CGFloat)i / (CGFloat)segs, 1.0);
        NSColor* c = MFAgentColor(hueT, alpha);
        NSBezierPath* edge = [NSBezierPath bezierPath];
        [edge moveToPoint:dense[i]];
        [edge lineToPoint:dense[i + 1]];
        edge.lineWidth = width * s;
        edge.lineCapStyle = NSLineCapStyleRound;
        edge.lineJoinStyle = NSLineJoinStyleRound;
        [c setStroke];
        [edge stroke];
    }
    free(dense);
}

@interface MFCursorView : NSView
@end

@implementation MFCursorView
- (BOOL)isFlipped { return YES; }

- (void)drawRect:(NSRect)dirty {
    (void)dirty;
    CGFloat s = g_scale;
    CGFloat ox = kPad * s;
    CGFloat oy = kPad * s;
    CGFloat tip = kTipInset * s;

    NSBezierPath* body = [NSBezierPath bezierPath];
    // Tip inset so bloom above/left isn't clipped by the panel.
    [body moveToPoint:NSMakePoint(ox + tip, oy + tip)];
    [body lineToPoint:NSMakePoint(ox + tip, oy + tip + 20 * s)];
    [body lineToPoint:NSMakePoint(ox + tip + 5 * s, oy + tip + 15 * s)];
    [body lineToPoint:NSMakePoint(ox + tip + 10 * s, oy + tip + 26 * s)];
    [body lineToPoint:NSMakePoint(ox + tip + 14 * s, oy + tip + 24 * s)];
    [body lineToPoint:NSMakePoint(ox + tip + 9 * s, oy + tip + 13 * s)];
    [body lineToPoint:NSMakePoint(ox + tip + 17 * s, oy + tip + 13 * s)];
    [body closePath]; // critical: closes back to tip (was skipped before)
    body.lineJoinStyle = NSLineJoinStyleRound;

    CFTimeInterval t = CACurrentMediaTime();
    // ~2.8s per lap — rainbow clearly cycles while pointing.
    CGFloat base = fmod(t * 0.36, 1.0);

    // Soft halo, then the arrow itself is the rainbow (not a white fill).
    NSBezierPath* flat = [body bezierPathByFlatteningPath];
    MFStrokeRainbow(flat, base, 6.0, 0.28, s);

    NSRect bb = body.bounds;
    NSPoint c = NSMakePoint(NSMidX(bb), NSMidY(bb));
    CGFloat ang = base * (CGFloat)M_PI * 2.0;
    CGFloat rad = hypot(bb.size.width, bb.size.height) * 0.7 + 4.0;
    NSPoint a = NSMakePoint(c.x - cos(ang) * rad, c.y - sin(ang) * rad);
    NSPoint z = NSMakePoint(c.x + cos(ang) * rad, c.y + sin(ang) * rad);
    NSArray* cols = @[
        MFAgentColor(base, 1.0),
        MFAgentColor(base + 0.2, 1.0),
        MFAgentColor(base + 0.4, 1.0),
        MFAgentColor(base + 0.6, 1.0),
        MFAgentColor(base + 0.8, 1.0),
        MFAgentColor(base + 1.0, 1.0),
    ];
    NSGradient* grad = [[NSGradient alloc] initWithColors:cols];
    [NSGraphicsContext saveGraphicsState];
    [body addClip];
    [grad drawFromPoint:a toPoint:z options:0];
    [NSGraphicsContext restoreGraphicsState];

    [[NSColor colorWithWhite:1.0 alpha:0.55] setStroke];
    body.lineWidth = 0.9 * s;
    [body stroke];
}
@end

static void move_to_mouse(void) {
    if (!g_panel || !g_active || g_suppressed) return;
    NSPoint p = [NSEvent mouseLocation];
    NSSize sz = g_panel.frame.size;
    CGFloat x = p.x - g_hotX;
    CGFloat y = p.y - (sz.height - g_hotY);
    [g_panel setFrameOrigin:NSMakePoint(x, y)];
}

static void redraw_cursor(void) {
    if (!g_panel || !g_active || g_suppressed || !g_draw) return;
    move_to_mouse();
    [g_draw setNeedsDisplay:YES];
}

static CVReturn MFDisplayLinkCallback(CVDisplayLinkRef link,
                                      const CVTimeStamp* now,
                                      const CVTimeStamp* output,
                                      CVOptionFlags flags,
                                      CVOptionFlags* outFlags,
                                      void* ctx) {
    (void)link; (void)now; (void)output; (void)flags; (void)outFlags; (void)ctx;
    dispatch_async(dispatch_get_main_queue(), ^{
        redraw_cursor();
        if (g_active && !g_suppressed) {
            [NSCursor hide];
        }
    });
    return kCVReturnSuccess;
}

static void start_display_link(void) {
    if (g_link) return;
    if (CVDisplayLinkCreateWithActiveCGDisplays(&g_link) != kCVReturnSuccess) {
        g_link = nil;
        return;
    }
    CVDisplayLinkSetOutputCallback(g_link, &MFDisplayLinkCallback, NULL);
    CVDisplayLinkStart(g_link);
}

static void stop_display_link(void) {
    if (!g_link) return;
    CVDisplayLinkStop(g_link);
    CVDisplayLinkRelease(g_link);
    g_link = nil;
}

static void on_mouse(NSEvent* ev) {
    (void)ev;
    redraw_cursor();
}

void moonfall_soft_cursor_start(const char* path, int hot_x, int hot_y) {
    (void)path;
    (void)hot_x;
    (void)hot_y;
    @autoreleasepool {
        g_scale = 0.88;
        g_hotX = (kPad + kTipInset) * g_scale;
        g_hotY = (kPad + kTipInset) * g_scale;

        NSSize panelSz = NSMakeSize(
            (kPad * 2 + kTipInset + 28) * g_scale,
            (kPad * 2 + kTipInset + 36) * g_scale);

        if (!g_panel) {
            NSRect r = NSMakeRect(0, 0, panelSz.width, panelSz.height);
            g_panel = [[NSPanel alloc] initWithContentRect:r
                                                 styleMask:NSWindowStyleMaskBorderless
                                                   backing:NSBackingStoreBuffered
                                                     defer:NO];
            g_panel.level = NSScreenSaverWindowLevel;
            g_panel.opaque = NO;
            g_panel.backgroundColor = NSColor.clearColor;
            g_panel.hasShadow = NO;
            g_panel.ignoresMouseEvents = YES;
            g_panel.hidesOnDeactivate = NO;
            g_panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces
                | NSWindowCollectionBehaviorStationary
                | NSWindowCollectionBehaviorFullScreenAuxiliary
                | NSWindowCollectionBehaviorIgnoresCycle;

            g_draw = [[MFCursorView alloc] initWithFrame:NSMakeRect(0, 0, panelSz.width, panelSz.height)];
            g_draw.wantsLayer = YES;
            g_draw.layer.masksToBounds = NO;
            if (@available(macOS 14.0, *)) {
                g_draw.clipsToBounds = NO;
            }
            g_panel.contentView = g_draw;
            g_panel.contentView.wantsLayer = YES;
            g_panel.contentView.layer.masksToBounds = NO;
            if (@available(macOS 14.0, *)) {
                g_panel.contentView.clipsToBounds = NO;
            }
        }

        [g_panel setContentSize:panelSz];
        g_draw.frame = NSMakeRect(0, 0, panelSz.width, panelSz.height);
        g_draw.layer.masksToBounds = NO;
        if (@available(macOS 14.0, *)) {
            g_draw.clipsToBounds = NO;
        }
        g_active = YES;
        [g_panel orderFrontRegardless];
        redraw_cursor();
        [NSCursor hide];
        start_display_link();

        NSEventMask mask = NSEventMaskMouseMoved | NSEventMaskLeftMouseDragged
            | NSEventMaskRightMouseDragged | NSEventMaskOtherMouseDragged;

        if (!g_localMonitor) {
            g_localMonitor = [NSEvent addLocalMonitorForEventsMatchingMask:mask
                                                                   handler:^NSEvent*(NSEvent* e) {
                on_mouse(e);
                return e;
            }];
        }
        if (!g_globalMonitor) {
            g_globalMonitor = [NSEvent addGlobalMonitorForEventsMatchingMask:mask
                                                                     handler:^(NSEvent* e) {
                on_mouse(e);
            }];
        }
    }
}

void moonfall_soft_cursor_tick(void) {
    if (!g_active || g_suppressed) return;
    @autoreleasepool {
        // DisplayLink drives the spin; tick is a backup + cursor hide.
        redraw_cursor();
        [NSCursor hide];
    }
}

void moonfall_soft_cursor_stop(void) {
    @autoreleasepool {
        g_active = NO;
        stop_display_link();
        if (g_localMonitor) {
            [NSEvent removeMonitor:g_localMonitor];
            g_localMonitor = nil;
        }
        if (g_globalMonitor) {
            [NSEvent removeMonitor:g_globalMonitor];
            g_globalMonitor = nil;
        }
        [g_panel orderOut:nil];
        [NSCursor unhide];
    }
}

void moonfall_soft_cursor_set_suppressed(int suppressed) {
    @autoreleasepool {
        g_suppressed = suppressed ? YES : NO;
        if (!g_panel) return;
        if (g_suppressed) {
            [g_panel orderOut:nil];
            [NSCursor unhide];
        } else if (g_active) {
            [g_panel orderFrontRegardless];
            redraw_cursor();
            [NSCursor hide];
            start_display_link();
        }
    }
}

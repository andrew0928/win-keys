#import "display_session.h"

// CoreGraphics may notify us off the main thread. No AppKit work in this callback.
static void reconfigure(CGDirectDisplayID display, CGDisplayChangeSummaryFlags flags, void *context) {
    win_keys_layout_changed();
}

@interface WinKeysBadge : NSPanel
@end
@implementation WinKeysBadge
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

static const CGFloat tileSize = 112, tileGap = 14;

void win_keys_close_badge(WKDisplaySession *s) {
    @autoreleasepool {
        [s->panel close];
        s->panel = nil;
        s->box = nil;
        s->label = nil;
    }
}

static void prepareWinKeysBadge(WKDisplaySession *s, NSScreen *screen) {
    s->panel=[[WinKeysBadge alloc] initWithContentRect:NSMakeRect(
        (NSWidth(screen.frame)-tileSize)/2, (NSHeight(screen.frame)-tileSize)/2, tileSize,tileSize)
        styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
        backing:NSBackingStoreBuffered defer:NO screen:screen];
    s->panel.releasedWhenClosed=NO;
    s->panel.opaque=NO;
    s->panel.contentView.clipsToBounds = YES;
    s->panel.backgroundColor=NSColor.clearColor;
    s->panel.ignoresMouseEvents=YES;
    s->panel.hidesOnDeactivate=NO;
    s->panel.level=NSStatusWindowLevel;
    s->panel.animationBehavior=NSWindowAnimationBehaviorNone;
    s->panel.collectionBehavior=NSWindowCollectionBehaviorCanJoinAllSpaces |
        NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorStationary |
        NSWindowCollectionBehaviorIgnoresCycle;
    s->box=[[NSView alloc] initWithFrame:NSMakeRect(0,0,tileSize,tileSize)];
    [s->panel.contentView addSubview:s->box];
    s->box.wantsLayer=YES;
    s->box.layer.backgroundColor=[NSColor colorWithWhite:0.08 alpha:0.82].CGColor;
    s->box.layer.borderColor=[NSColor colorWithWhite:1 alpha:0.35].CGColor;
    s->box.layer.borderWidth=1;
    s->label=[NSTextField labelWithString:@"1"];
    s->label.textColor=NSColor.whiteColor;
    s->label.alignment=NSTextAlignmentCenter;
    [s->box addSubview:s->label];
}


bool win_keys_prepare_badge(void) {
    @autoreleasepool {
        prepareDisplayAPI();
        [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        return CGDisplayRegisterReconfigurationCallback(reconfigure, NULL) == kCGErrorSuccess;
    }
}

void win_keys_stop_badge(bool registered) {
    @autoreleasepool {
        if (registered) CGDisplayRemoveReconfigurationCallback(reconfigure, NULL);
        releaseDisplayAPI();
    }
}

// The tap needs to return after one source, but CFRunLoop alone does not
// dispatch AppKit's display changes. Drain this process's pending events on
// the main thread, outside the tap and before looking up any NSScreen.
int32_t win_keys_shortcut_turn(double timeout) {
    @autoreleasepool {
        SInt32 result = CFRunLoopRunInMode(kCFRunLoopDefaultMode, timeout, true);
        if (result == kCFRunLoopRunFinished) return result;
        // Never wait a second time or starve the shortcut state machine.
        for (unsigned i = 0; i < 32; ++i) {
            NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny
                untilDate:NSDate.distantPast inMode:NSDefaultRunLoopMode dequeue:YES];
            if (!event) break;
            [NSApp sendEvent:event];
        }
        return result;
    }
}

// Use the same live Quartz geometry as cursor positioning. AppKit's Y axis
// runs up from the bottom of the primary display, even on offset screens.
static NSRect badgeFrame(CGDirectDisplayID display) {
    CGRect bounds = CGDisplayBounds(display);
    if (!CGDisplayIsActive(display) || CGRectIsEmpty(bounds)) return NSZeroRect;
    bounds.origin.y = CGRectGetHeight(CGDisplayBounds(CGMainDisplayID())) - CGRectGetMaxY(bounds);
    return bounds;
}

static bool windowBounds(WKDisplaySession *s, CGRect *actual) {
    @autoreleasepool {
        NSInteger number = s->panel.windowNumber;
        if (number <= 0) return false;
        NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
            kCGWindowListOptionIncludingWindow, (CGWindowID)number));
        NSDictionary *bounds = windows.firstObject[@"kCGWindowBounds"];
        return bounds && CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)bounds, actual)
            && !CGRectIsEmpty(*actual);
    }
}

static bool offCenter(CGRect actual, CGRect target) {
    return !CGRectIsEmpty(target) &&
        (fabs(CGRectGetMidX(actual)-CGRectGetMidX(target)) >= 1 ||
         fabs(CGRectGetMidY(actual)-CGRectGetMidY(target)) >= 1);
}

// Check the visible window independently of AppKit's requested frame.
static void verifyPlacement(WKDisplaySession *s, CGDirectDisplayID display, NSRect frame) {
    if (!s->panel.visible) return;
    CGRect actual;
    bool measured = windowBounds(s, &actual);
    if (measured && !offCenter(actual, CGDisplayBounds(display))) return;
    NSRect current = s->panel.frame;
    NSPoint origin = NSMakePoint(NSMidX(frame)-NSWidth(current)/2,
                                 NSMidY(frame)-NSHeight(current)/2);
    if (NSEqualPoints(origin, current.origin)) {
        // Avoid a no-op setFrame when the cached position disagrees.
        if (!measured) return;
        [s->panel setFrameOrigin:NSMakePoint(origin.x+1, origin.y)];
    }
    [s->panel setFrameOrigin:origin];
}

// Keep the number centered even at the first and last Space.
static void drawRow(WKDisplaySession *s, NSRect frame, SpaceRow row) {
    s->shown = row;
    // Keep the window stable across positions and clip at the target display.
    NSUInteger neighbors = row.left + row.right;
    CGFloat size = tileSize;
    CGFloat pitch = size + tileGap;
    CGFloat width = MIN(NSWidth(frame), size + 2 * neighbors * pitch);
    CGFloat panelHeight = MIN(NSHeight(frame), size);
    NSRect bounds = NSMakeRect(NSMidX(frame) - width/2, NSMidY(frame) - panelHeight/2,
                               width, panelHeight);
    if (!NSEqualRects(s->panel.frame, bounds)) [s->panel setFrame:bounds display:NO];
    s->box.frame = NSMakeRect((width-size)/2, (panelHeight-size)/2, size, size);
    s->box.layer.cornerRadius = size/5;
    s->label.font = [NSFont monospacedDigitSystemFontOfSize:size * 0.625 weight:NSFontWeightSemibold];
    CGFloat height = s->label.intrinsicContentSize.height;
    s->label.frame = NSMakeRect(0, (size-height)/2, size, height);
    while (s->panel.contentView.subviews.count > neighbors + 1)
        [s->panel.contentView.subviews.lastObject removeFromSuperview];
    NSUInteger index = 1; // subview zero is the numbered s->box
    for (NSInteger i = -(NSInteger)row.left; i <= (NSInteger)row.right; ++i) {
        if (!i) continue;
        NSRect rect = NSOffsetRect(s->box.frame, i * pitch, 0);
        NSView *tile;
        if (index < s->panel.contentView.subviews.count) {
            tile = s->panel.contentView.subviews[index];
            tile.frame = rect;
        } else {
            tile = [[NSView alloc] initWithFrame:rect];
            tile.wantsLayer = YES;
            [s->panel.contentView addSubview:tile];
        }
        ++index;
        tile.layer.cornerRadius = size/5;
        tile.layer.borderWidth = 2;
        tile.layer.borderColor = [NSColor colorWithWhite:1 alpha:0.9].CGColor;
        tile.layer.backgroundColor = [NSColor colorWithWhite:0.08 alpha:0.64].CGColor;
    }
    [s->panel displayIfNeeded];
}

static double uptime(void) {
    return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e9;
}


// This is called after the event loop's pool has drained. In particular,
// orderOut: can autorelease the panel, keeping an entire selection alive.
void win_keys_badge_will_switch(WKDisplaySession *s, bool right) {
    @autoreleasepool {
        if (s->panel.visible) [s->panel orderOut:nil];
        double now = uptime();
        beginArrow(&s->refresh, s->shown, right, now);
        s->nextRefresh = now + 0.016;
    }
}

static void presentRow(WKDisplaySession *s, uint64_t revision, SpaceRow row, NSRect frame) {
    if (!s->panel || s->generation != win_keys_layout_generation()) return;
    if (!acceptSnapshot(&s->refresh, revision, row, uptime())) {
        s->nextRefresh = uptime() + 0.032;
        return;
    }
    if (s->panel.visible && s->shown.left == row.left && s->shown.right == row.right) return;
    drawRow(s, frame, row);
    if (!s->panel.visible) [s->panel orderFrontRegardless];
    verifyPlacement(s, s->destination, frame);
}

// Driven by the main loop, never the event tap. A query finishes in this
// call. No timer, block, or enqueued result can outlive its display session.
bool win_keys_refresh_badge(WKDisplaySession *s) {
    @autoreleasepool {
        if (!s->panel || s->generation != win_keys_layout_generation()) return false;
        if (uptime() < s->nextRefresh) return true;
        NSRect frame = badgeFrame(s->destination);
        if (NSIsEmptyRect(frame)) return false;
        verifyPlacement(s, s->destination, frame);
        uint64_t revision = s->refresh.revision;
        SpaceRow row = s->separate ? readRow(s->destination) : (SpaceRow){0,0};
        if (s->generation != win_keys_layout_generation()) return false;
        s->nextRefresh = uptime() + 0.12;
        presentRow(s, revision, row, frame);
        return true;
    }
}

bool win_keys_open_badge(WKDisplaySession *s, uint32_t number) {
    @autoreleasepool {
        if (s->panel || !number || !s->destination || s->generation != win_keys_layout_generation())
            return false;
        for (NSScreen *screen in NSScreen.screens) {
            if ([screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue] != s->destination) continue;
            if (NSIsEmptyRect(badgeFrame(s->destination))) break;
            prepareWinKeysBadge(s, screen);
            if (!s->panel) return false;
            s->label.stringValue = @(number).stringValue;
            s->separate = NSScreen.screensHaveSeparateSpaces;
            return true;
        }
        return false;
    }
}

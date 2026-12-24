#import "session_space.h"
#import <Carbon/Carbon.h>
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>

#import "display_session.h"

void win_keys_cancel_focus(WKDisplaySession *s) {
    if (s->pendingFocusWindow) CFRelease(s->pendingFocusWindow);
    s->pendingFocusWindow = NULL;
    s->pendingFocusID = 0;
    s->pendingFocusPID = 0;
    s->pendingFocusSpace = 0;
    s->pendingFocusDirect = false;
}

static CGPoint pointer(void) {
    CGEventRef event = CGEventCreate(NULL);
    if (!event) return CGPointMake(NAN, NAN);
    CGPoint point = CGEventGetLocation(event);
    CFRelease(event);
    return point;
}

static bool nearPoint(CGPoint a, CGPoint b) {
    return fabs(a.x - b.x) < 1 && fabs(a.y - b.y) < 1;
}

static NSNumber *frontWindow(NSRunningApplication *app) {
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, 0));
    for (NSDictionary *window in windows) {
        if ([window[@"kCGWindowOwnerPID"] intValue] == app.processIdentifier &&
            [window[@"kCGWindowLayer"] intValue] == 0)
            return window[@"kCGWindowNumber"];
    }
    return nil;
}

static bool windowValue(AXUIElementRef element, CFStringRef key, AXValueType type, void *out) {
    CFTypeRef value = NULL;
    if (AXUIElementCopyAttributeValue(element, key, &value) != kAXErrorSuccess ||
        !value) return false;
    bool ok = CFGetTypeID(value) == AXValueGetTypeID() && AXValueGetValue(value, type, out);
    CFRelease(value);
    return ok;
}

static bool originalVisible(WKDisplaySession *s) {
    if (!s->windowID || !s->focusedWindow || s->original.terminated || s->original.hidden) return false;
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionIncludingWindow, s->windowID.unsignedIntValue));
    NSDictionary *info = windows.firstObject;
    NSDictionary *bounds = info[@"kCGWindowBounds"];
    CGRect frame;
    if (![info[@"kCGWindowIsOnscreen"] boolValue] ||
        ![s->windowID isEqual:info[@"kCGWindowNumber"]] ||
        [info[@"kCGWindowOwnerPID"] intValue] != s->original.processIdentifier ||
        ![bounds isKindOfClass:NSDictionary.class] ||
        !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)bounds, &frame) ||
        CGRectIsEmpty(frame) ||
        (s->sourceSpace && !CGRectIntersectsRect(frame, s->sourceBounds)) ||
        (!s->localSelection && CGRectIntersectsRect(frame, s->destinationBounds))) return false;

    // The first Quartz window for a PID need not be its focused AX window.
    // Never use a sibling on another display to justify raising a hidden window.
    CGRect focusedFrame;
    return windowValue(s->focusedWindow, kAXPositionAttribute, kAXValueCGPointType, &focusedFrame.origin) &&
        windowValue(s->focusedWindow, kAXSizeAttribute, kAXValueCGSizeType, &focusedFrame.size) &&
        CGRectEqualToRect(frame, focusedFrame);
}

static void forget(WKDisplaySession *s) {
    win_keys_cancel_focus(s);
    if (s->focusedWindow) CFRelease(s->focusedWindow);
    s->focusedWindow = NULL;
    s->original = nil;
    s->windowID = nil;
    s->destination = 0;
    s->destinationBounds = s->sourceBounds = CGRectZero;
    s->origin = s->target = CGPointZero;
    s->sourceDisplay = nil;
    s->destinationDisplay = nil;
    s->sourceSpace = 0;
    s->localSelection = false;
    s->didWarp = false;
}

static bool validDestination(WKDisplaySession *s) {
    return s->generation == win_keys_layout_generation() && s->destination &&
        CGDisplayIsActive(s->destination) &&
        CGRectEqualToRect(s->destinationBounds, CGDisplayBounds(s->destination));
}

static bool begin(WKDisplaySession *s, uint32_t display, CGRect bounds) {
    @autoreleasepool {
        if (s->destination || NSEvent.pressedMouseButtons ||
            (!NSScreen.screensHaveSeparateSpaces && NSScreen.screens.count > 1)) return false;
        s->origin = pointer();
        if (!isfinite(s->origin.x) || !isfinite(s->origin.y)) { forget(s); return false; }
        s->sourceSpace = inspectSpace(&s->sourceDisplay);
        NSString *selected = displayUUID(display);
        s->sourceBounds = CGRectNull;
        for (NSScreen *screen in NSScreen.screens) {
            CGDirectDisplayID candidate = [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
            if ([displayUUID(candidate) isEqual:s->sourceDisplay]) s->sourceBounds = CGDisplayBounds(candidate);
        }
        if (!s->sourceSpace || !selected || CGRectIsNull(s->sourceBounds)) {
            forget(s);
            return false;
        }
        s->localSelection = [selected isEqual:s->sourceDisplay];
        s->original = NSWorkspace.sharedWorkspace.frontmostApplication;
        s->windowID = frontWindow(s->original);
        if (s->windowID) {
            AXUIElementRef app = AXUIElementCreateApplication(s->original.processIdentifier);
            if (app) {
                AXUIElementSetMessagingTimeout(app, 0.08);
                CFTypeRef window = NULL;
                if (AXUIElementCopyAttributeValue(app, kAXFocusedWindowAttribute, &window) == kAXErrorSuccess) {
                    if (CFGetTypeID(window) == AXUIElementGetTypeID()) {
                        s->focusedWindow = window;
                        AXUIElementSetMessagingTimeout(s->focusedWindow, 0.08);
                    } else CFRelease(window);
                }
                CFRelease(app);
            }
        }
        s->destinationDisplay = selected;
        s->destination = display;
        s->destinationBounds = bounds;
        // The menu-bar display can keep keyboard focus after the pointer leaves it.
        // Only skip positioning when both are already on the selected display.
        bool pointerOnTarget = CGRectContainsPoint(bounds, s->origin);
        s->didWarp = !s->localSelection || !pointerOnTarget;
        s->target = s->didWarp ? CGPointMake(CGRectGetMidX(bounds), CGRectGetMidY(bounds)) : s->origin;
        if (!validDestination(s) || NSEvent.pressedMouseButtons || !nearPoint(pointer(), s->origin) ||
            (s->didWarp && CGWarpMouseCursorPosition(s->target) != kCGErrorSuccess)) {
            forget(s);
            return false;
        }
        return true;
    }
}

// 0 = unsafe or unknown, 1 = already positioned, 2 = warped, verify before posting.
int win_keys_select_display(WKDisplaySession *s, uint32_t display, CGRect bounds) {
    if (!begin(s, display, bounds)) return 0;
    return s->didWarp ? 2 : 1;
}

bool win_keys_step_safe(WKDisplaySession *s) {
    @autoreleasepool {
        CGPoint point = pointer();
        return validDestination(s) && !NSEvent.pressedMouseButtons &&
            CGRectContainsPoint(s->destinationBounds, point) && nearPoint(point, s->target);
    }
}

uint64_t win_keys_destination_space(WKDisplaySession *s) {
    @autoreleasepool {
        return win_keys_step_safe(s) ? inspectSpace(&s->destinationDisplay) : 0;
    }
}

static bool eligibleWindow(WKDisplaySession *s, NSDictionary *info, CGRect *frame) {
    NSDictionary *bounds = info[@"kCGWindowBounds"];
    return [info[@"kCGWindowIsOnscreen"] boolValue] &&
        [info[@"kCGWindowNumber"] unsignedIntValue] &&
        [info[@"kCGWindowOwnerPID"] intValue] > 0 &&
        [info[@"kCGWindowLayer"] intValue] == 0 &&
        [info[@"kCGWindowAlpha"] doubleValue] > 0 &&
        [bounds isKindOfClass:NSDictionary.class] &&
        CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)bounds, frame) &&
        !CGRectIsEmpty(*frame) && frame->size.width > 1 && frame->size.height > 1 &&
        CGRectContainsRect(s->destinationBounds, *frame);
}

// Resolve the exact Quartz window when macOS exposes the read-only AX ID.
// The public geometry fallback is allowed only for a unique close frame;
// a known different ID can never match.
static CGWindowID axWindowID(AXUIElementRef element) {
    CGWindowID wid = 0;
    return displayAPI.getWindow && displayAPI.getWindow(element, &wid) == kAXErrorSuccess ? wid : 0;
}

static bool nearFrame(CGRect a, CGRect b) {
    return fabs(a.origin.x - b.origin.x) <= 1 &&
        fabs(a.origin.y - b.origin.y) <= 1 &&
        fabs(a.size.width - b.size.width) <= 1 &&
        fabs(a.size.height - b.size.height) <= 1;
}

static bool focusError(const char *reason) {
    fprintf(stderr, "space focus unavailable: %s\n", reason);
    return false;
}

// Use Quartz front-to-back order and never activate an app unless its exact
// visible window has been identified. Keep all logs free of titles and input.
static bool focusContext(WKDisplaySession *s, uint64_t expected, bool direct) {
    if (IsSecureEventInputEnabled() || !win_keys_step_safe(s)) return false;
    if (expected) return win_keys_destination_space(s) == expected;
    // A direct focus has no pending animation. A private Space ID may
    // be unavailable; the currently visible exact window is authoritative.
    // The post-switch path still requires a known stable Space ID.
    return direct;
}

// 0 = rejected/cancelled, 1 = confirmed exact keyboard focus, 2 = pending.
enum FocusStatus { FocusRejected, FocusConfirmed, FocusPending };

static bool focusIdentityMatches(CGWindowID observed, CGWindowID expected, bool sameElement) {
    // A known different window ID can never succeed even if the app is active.
    return observed != 0 ? observed == expected : sameElement;
}

static bool sameFocusWindow(AXUIElementRef actual, AXUIElementRef target, CGWindowID wid) {
    return actual && target && focusIdentityMatches(axWindowID(actual), wid, CFEqual(actual, target));
}

static bool actualFocus(AXUIElementRef ax, AXUIElementRef match, CGWindowID wid, NSRunningApplication *app) {
    if (!app.active) return false;
    CFTypeRef actual = NULL;
    AXError queried = AXUIElementCopyAttributeValue(ax, kAXFocusedWindowAttribute, &actual);
    bool focused = queried == kAXErrorSuccess && actual &&
        CFGetTypeID(actual) == AXUIElementGetTypeID() &&
        sameFocusWindow((AXUIElementRef)actual, match, wid);
    if (actual) CFRelease(actual);
    return focused && app.active &&
        NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == app.processIdentifier;
}

static CGWindowID frontEligibleID(WKDisplaySession *s) {
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, 0));
    for (NSDictionary *info in windows) {
        CGRect frame;
        if (!eligibleWindow(s, info, &frame)) continue;
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:
            [info[@"kCGWindowOwnerPID"] intValue]];
        if (app && !app.hidden && !app.terminated &&
            app.activationPolicy == NSApplicationActivationPolicyRegular)
            return [info[@"kCGWindowNumber"] unsignedIntValue];
    }
    return 0;
}

static int focusDestination(WKDisplaySession *s, uint64_t expected, bool direct) {
    @autoreleasepool {
        win_keys_cancel_focus(s);
        if (!focusContext(s, expected, direct))
            return focusError("destination changed or secure input");
        NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, 0));
        for (NSDictionary *info in windows) {
            CGRect frame;
            if (!eligibleWindow(s, info, &frame)) continue;
            CGWindowID wid = [info[@"kCGWindowNumber"] unsignedIntValue];
            pid_t pid = [info[@"kCGWindowOwnerPID"] intValue];
            NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
            if (!app || app.hidden || app.terminated ||
                app.activationPolicy != NSApplicationActivationPolicyRegular) continue;
            AXUIElementRef ax = AXUIElementCreateApplication(pid);
            if (!ax) return focusError("cannot create AX application");
            AXUIElementSetMessagingTimeout(ax, 0.08);
            CFTypeRef value = NULL;
            AXError status = AXUIElementCopyAttributeValue(ax, kAXWindowsAttribute, &value);
            if (status != kAXErrorSuccess || !value) {
                CFRelease(ax);
                fprintf(stderr, "space focus unavailable: AX windows status=%d\n", status);
                return false;
            }
            NSTimeInterval deadline = NSProcessInfo.processInfo.systemUptime + 0.20;
            AXUIElementRef match = NULL, geometryMatch = NULL;
            bool ambiguous = false, scanned = true;
            if (CFGetTypeID(value) == CFArrayGetTypeID()) {
                CFIndex count = CFArrayGetCount(value);
                if (count > 64) scanned = false;
                for (CFIndex n = 0; n < MIN(count, 64); ++n) {
                    if (NSProcessInfo.processInfo.systemUptime > deadline) { scanned = false; break; }
                    CFTypeRef item = CFArrayGetValueAtIndex(value, n);
                    if (CFGetTypeID(item) != AXUIElementGetTypeID()) continue;
                    AXUIElementRef element = (AXUIElementRef)item;
                    AXUIElementSetMessagingTimeout(element, 0.08);
                    CGWindowID id = axWindowID(element);
                    if (id == wid) { match = element; break; }
                    if (id) continue;
                    CGRect other;
                    if (!windowValue(element, kAXPositionAttribute, kAXValueCGPointType, &other.origin) ||
                        !windowValue(element, kAXSizeAttribute, kAXValueCGSizeType, &other.size) ||
                        !nearFrame(frame, other)) continue;
                    if (geometryMatch) ambiguous = true;
                    geometryMatch = element;
                }
                if (!match && scanned && !ambiguous) match = geometryMatch;
            }
            if (!match) {
                CFRelease(value);
                CFRelease(ax);
                return focusError(ambiguous ? "ambiguous AX geometry" : "no matching AX window");
            }
            int result = FocusRejected;
            if (NSProcessInfo.processInfo.systemUptime <= deadline && focusContext(s, expected, direct)) {
                NSArray *latest = CFBridgingRelease(CGWindowListCopyWindowInfo(
                    kCGWindowListOptionIncludingWindow, wid));
                NSDictionary *candidate = latest.firstObject;
                CGRect latestFrame;
                if ([candidate[@"kCGWindowNumber"] isEqual:info[@"kCGWindowNumber"]] &&
                    [candidate[@"kCGWindowOwnerPID"] intValue] == pid &&
                    eligibleWindow(s, candidate, &latestFrame) && nearFrame(frame, latestFrame) &&
                    frontEligibleID(s) == wid && focusContext(s, expected, direct)) {
                    // AXRaise alone is not a keyboard-focus operation. Make
                    // this identified window main before activating its app.
                    Boolean settable = false;
                    AXError main = kAXErrorAttributeUnsupported;
                    if (AXUIElementIsAttributeSettable(match, kAXMainAttribute, &settable) == kAXErrorSuccess && settable)
                        main = AXUIElementSetAttributeValue(match, kAXMainAttribute, kCFBooleanTrue);
                    BOOL activated = app.active || [app activateWithOptions:0];
                    AXError raised = AXUIElementPerformAction(match, kAXRaiseAction);
                    bool verified = actualFocus(ax, match, wid, app);
                    // Activation and raising are requests, not evidence of focus.
                    // Keep the exact AX window only until a bounded verification.
                    if (verified) {
                        result = FocusConfirmed;
                    } else if (activated || raised == kAXErrorSuccess || main == kAXErrorSuccess) {
                        s->pendingFocusWindow = (AXUIElementRef)CFRetain(match);
                        s->pendingFocusID = wid;
                        s->pendingFocusPID = pid;
                        s->pendingFocusSpace = expected;
                        s->pendingFocusDirect = direct;
                        result = FocusPending;
                    }
                    fprintf(stderr, "space focus request: accepted=%d verified=%d main=%d raise=%d activation=%d\n",
                            result != FocusRejected, verified, main, raised, activated);
                } else {
                    focusError("visible window changed");
                }
            } else {
                focusError("window lookup expired or Space changed");
            }
            CFRelease(value);
            CFRelease(ax);
            return result;
        }
        return focusError("no eligible window on target display");
    }
}

int win_keys_focus_destination(WKDisplaySession *s, uint64_t expected) {
    return focusDestination(s, expected, false);
}

int win_keys_focus_current_destination(WKDisplaySession *s) {
    uint64_t expected = win_keys_destination_space(s);
    fprintf(stderr, "space direct focus: target Space known=%d\n", expected != 0);
    return focusDestination(s, expected, true);
}

// Read only; never reissue activation while waiting. A sibling window of
// the same app is not success; the selected window must still be visible.
int win_keys_poll_focus(WKDisplaySession *s) {
    @autoreleasepool {
        if (!s->pendingFocusWindow || !focusContext(s, s->pendingFocusSpace, s->pendingFocusDirect)) {
            win_keys_cancel_focus(s);
            return FocusRejected;
        }
        NSArray *latest = CFBridgingRelease(CGWindowListCopyWindowInfo(
            kCGWindowListOptionIncludingWindow, s->pendingFocusID));
        NSDictionary *candidate = latest.firstObject;
        CGRect frame;
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:s->pendingFocusPID];
        if (!app || app.hidden || app.terminated ||
            [candidate[@"kCGWindowNumber"] unsignedIntValue] != s->pendingFocusID ||
            [candidate[@"kCGWindowOwnerPID"] intValue] != s->pendingFocusPID ||
            !eligibleWindow(s, candidate, &frame)) {
            win_keys_cancel_focus(s);
            return FocusRejected;
        }
        if (!app.active) return FocusPending;
        AXUIElementRef ax = AXUIElementCreateApplication(s->pendingFocusPID);
        if (!ax) { win_keys_cancel_focus(s); return FocusRejected; }
        AXUIElementSetMessagingTimeout(ax, 0.06);
        bool verified = actualFocus(ax, s->pendingFocusWindow, s->pendingFocusID, app);
        CFRelease(ax);
        if (verified) {
            win_keys_cancel_focus(s);
            fprintf(stderr, "space focus verified asynchronously\n");
            return FocusConfirmed;
        }
        return FocusPending;
    }
}

void win_keys_end_step(WKDisplaySession *s, bool restoreFocus) {
    @autoreleasepool {
        if (!win_keys_step_safe(s)) {
            forget(s);
            return;
        }
        if (!sameSpace(s->sourceSpace, inspectSpace(&s->sourceDisplay))) {
            forget(s);
            return;
        }
        bool returned = !s->didWarp || CGWarpMouseCursorPosition(s->origin) == kCGErrorSuccess;
        if (returned && restoreFocus && s->focusedWindow &&
            (!s->original.active || ![s->windowID isEqual:frontWindow(s->original)]) &&
            originalVisible(s) && (s->original.active || [s->original activateWithOptions:0])) {
            AXUIElementPerformAction(s->focusedWindow, kAXRaiseAction);
        }
        forget(s);
    }
}

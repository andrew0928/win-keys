// Explicit GUI smoke test. Displays only the badge, never posts input.
#import "../src/macos/display_session.m"
#import "../src/macos/badge.m"
#include <mach/mach.h>
#include <assert.h>
// Use the service loop, including while no panel or selection exists.
static void runTurns(double seconds) {
    double end = uptime() + seconds;
    do {
        int32_t result = win_keys_shortcut_turn(0.01);
        assert(result == kCFRunLoopRunHandledSource || result == kCFRunLoopRunTimedOut ||
               result == kCFRunLoopRunStopped);
    } while (uptime() < end);
}

// Queue a marker inside this application. It never reaches any other app
// or the keyboard tap. CFRunLoopRunInMode alone leaves this queue unread.
static void checkAppKitDispatch(void) {
    NSEvent *marker = [NSEvent otherEventWithType:NSEventTypeApplicationDefined
        location:NSZeroPoint modifierFlags:0 timestamp:uptime() windowNumber:0
        context:nil subtype:0 data1:27 data2:0];
    [NSApp postEvent:marker atStart:YES];
    runTurns(0.05);
    assert(![NSApp nextEventMatchingMask:NSEventMaskApplicationDefined
        untilDate:NSDate.distantPast inMode:NSDefaultRunLoopMode dequeue:NO]);
}

static void checkRow(WKDisplaySession *s, NSRect frame, SpaceRow row) {
    assert(s->panel.contentView.subviews.count == 1 + row.left + row.right);
    assert(NSWidth(s->box.frame) == 112 && NSHeight(s->box.frame) == 112);
    assert(s->panel.contentView.clipsToBounds);
    assert(NSHeight(s->panel.frame) <= NSHeight(frame));
    assert(NSWidth(s->panel.frame) <= NSWidth(frame));
    assert(fabs(NSMinX(s->panel.frame)+NSMidX(s->box.frame)-NSMidX(frame)) < 1);
    assert(fabs(NSMinY(s->panel.frame)+NSMidY(s->box.frame)-NSMidY(frame)) < 1);
    assert(s->label.intrinsicContentSize.height <= NSHeight(s->box.frame));
    NSUInteger left = 0;
    for (NSView *tile in s->panel.contentView.subviews) {
        assert(NSEqualSizes(tile.frame.size, s->box.frame.size));
        assert(NSMidY(tile.frame) == NSMidY(s->box.frame));
        if (tile != s->box) assert(!NSIntersectsRect(tile.frame, s->box.frame));
        if (NSMinX(tile.frame) < NSMinX(s->box.frame)) ++left;
    }
    assert(left == row.left);
}

// Compare the visible window with Quartz, independently of AppKit's cached frame.
static void checkPlacement(WKDisplaySession *s, uint32_t display) {
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionIncludingWindow, (CGWindowID)s->panel.windowNumber));
    CGRect actual;
    assert(windows.count == 1);
    assert(CGRectMakeWithDictionaryRepresentation(
        (__bridge CFDictionaryRef)windows[0][@"kCGWindowBounds"], &actual));
    CGRect target = CGDisplayBounds(display);
    assert(fabs(CGRectGetMidX(actual) - CGRectGetMidX(target)) < 1);
    assert(fabs(CGRectGetMidY(actual) - CGRectGetMidY(target)) < 1);
}

// Drive main-thread completions deterministically without posting any keys.
static WKDisplaySession *openBadge(uint32_t display, unsigned number) {
    WKDisplaySession *s = [WKDisplaySession new];
    s->generation = win_keys_layout_generation();
    s->destination = display;
    assert(win_keys_open_badge(s, number));
    s->panel.alphaValue = 0;
    return s;
}

static void checkVisibility(uint32_t display) {
    SpaceRow first = {0,2}, middle = {1,1}, last = {2,0};
    WKDisplaySession *s = openBadge(display, 1);
    NSRect frame = badgeFrame(display);
    assert(!s->panel.visible);
    presentRow(s, 0, first, frame);
    assert(s->panel.visible && s->shown.right == 2);
    WinKeysBadge *original = s->panel;
    win_keys_badge_will_switch(s, true);
    assert(!s->panel.visible);
    uint64_t old = s->refresh.revision;
    presentRow(s, old, middle, frame);
    assert(!s->panel.visible);
    win_keys_badge_will_switch(s, true);
    presentRow(s, old, middle, frame);
    presentRow(s, s->refresh.revision, middle, frame);
    assert(!s->panel.visible && s->shown.right == 2);
    presentRow(s, s->refresh.revision, last, frame);
    assert(!s->panel.visible);
    presentRow(s, s->refresh.revision, last, frame);
    assert(s->panel == original && s->panel.visible && s->shown.left == 2);
    // A boundary yields the same row and must restore visibility.
    win_keys_badge_will_switch(s, true);
    presentRow(s, s->refresh.revision, last, frame);
    presentRow(s, s->refresh.revision, last, frame);
    assert(s->panel.visible);
    win_keys_badge_will_switch(s, false);
    uint64_t pending = s->refresh.revision;
    win_keys_close_badge(s);
    presentRow(s, pending, middle, frame);
    assert(!s->panel && !original.visible);
    WKDisplaySession *next = openBadge(display, 1);
    presentRow(s, 0, last, frame);
    assert(!next->panel.visible);
    win_keys_close_badge(next);
}

static void checkGeometry(void) {
    @autoreleasepool {
        WKDisplaySession *s = [WKDisplaySession new];
        checkAppKitDispatch();
        assert(!s->panel && !s->box && !s->label);
        assert(!win_keys_open_badge(s, 1));
        assert(!s->panel && !s->box && !s->label);
        uint64_t before = win_keys_layout_generation();
        reconfigure(0, 0, NULL);
        assert(win_keys_layout_generation() != before);
        assert(!s->panel);
        NSScreen *first = NSScreen.screens.firstObject;
        prepareWinKeysBadge(s, first);
        s->panel.alphaValue = 0;
        SpaceRow cases[] = {{0,0},{0,2},{1,1},{2,0},{0,16},{13,3}};
        NSRect frame = NSMakeRect(-1024, 100, 1024, 768);
        for (size_t i = 0; i < sizeof(cases)/sizeof(*cases); ++i) {
            drawRow(s, frame, cases[i]);
            checkRow(s, frame, cases[i]);
            if (i >= 4) assert(NSWidth(s->panel.frame) == NSWidth(frame));
        }
        // At 300 points wide, both neighboring tiles are cut off by 32 points.
        NSRect narrow = NSMakeRect(-300, 100, 300, 240);
        drawRow(s, narrow, (SpaceRow){1,1});
        checkRow(s, narrow, (SpaceRow){1,1});
        assert(NSEqualRects(s->panel.frame, NSMakeRect(-300,164,300,112)));
        for (NSView *tile in s->panel.contentView.subviews) {
            if (tile == s->box) continue;
            assert(fabs(NSMidX(tile.frame) - NSMidX(s->box.frame)) == 126);
            assert(NSWidth(NSIntersectionRect(tile.frame, s->panel.contentView.bounds)) == 80);
        }
        // A three-Space transition must not resize the window or replace its tiles.
        drawRow(s, frame, (SpaceRow){0,2});
        NSRect initialFrame = s->panel.frame;
        NSArray *tiles = s->panel.contentView.subviews.copy;
        for (NSUInteger i = 1; i <= 2; i++) {
            SpaceRow next = {i,2-i};
            drawRow(s, frame, next);
            checkRow(s, frame, next);
            assert(NSEqualRects(initialFrame, s->panel.frame));
            assert([tiles isEqualToArray:s->panel.contentView.subviews]);
        }
        win_keys_close_badge(s);
        if (NSScreen.screensHaveSeparateSpaces)
            checkVisibility([first.deviceDescription[@"NSScreenNumber"] unsignedIntValue]);
        int n = 0;
        for (NSScreen *screen in NSScreen.screens) {
            uint32_t display = [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
            SpaceRow expected = NSScreen.screensHaveSeparateSpaces ? readRow(display) : (SpaceRow){0,0};
            s = openBadge(display, ++n);
            assert(win_keys_refresh_badge(s));
            WinKeysBadge *initial = s->panel;
            runTurns(0.35);
            assert(s->panel.visible && !s->panel.keyWindow && s->panel.ignoresMouseEvents);
            checkRow(s, screen.frame, expected);
            checkPlacement(s, display);
            // Simulate an external relocation without changing the Space row.
            [s->panel setFrameOrigin:NSMakePoint(0, CGRectGetHeight(CGDisplayBounds(CGMainDisplayID()))-NSHeight(s->panel.frame))];
            runTurns(0.08);
            CGRect displaced;
            assert(windowBounds(s, &displaced));
            CGRect target = CGDisplayBounds(display);
            assert(offCenter(CGRectMake(0,0,616,112), target));
            assert(offCenter(displaced, target));
            s->nextRefresh = 0;
            assert(win_keys_refresh_badge(s));
            runTurns(0.45);
            checkPlacement(s, display);
            assert(s->panel == initial);
            win_keys_close_badge(s);
            assert(!s->panel && !s->box && !s->label && !initial.visible);
            s = openBadge(display, n);
            assert(s->panel && s->panel != initial);
            win_keys_close_badge(s);
            runTurns(0.15);
            assert(!s->panel && !s->box && !s->label);
        }
        if (n >= 2) {
            for (int i = 0; i < 3; ++i) {
                int index = i % 2;
                NSScreen *monitor = NSScreen.screens[index];
                uint32_t display = [monitor.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
                win_keys_close_badge(s);
                s = openBadge(display, index+1);
                assert(win_keys_refresh_badge(s));
                NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:0.5];
                while (!s->panel.visible && limit.timeIntervalSinceNow > 0)
                    runTurns(0.01);
                assert(s->panel.visible);
                runTurns(0.04);
                checkPlacement(s, display);
            }
            runTurns(0.4);
            checkPlacement(s, [first.deviceDescription[@"NSScreenNumber"] unsignedIntValue]);
            assert([s->label.stringValue isEqual:@"1"]);
            win_keys_close_badge(s);
            win_keys_close_badge(s);
        }
        printf("badge checks passed: %d screens\n", n);
    }
}

// Use the same ownership transfers as the Rust bridge. In particular, do
// not put a per-cycle pool around will_switch: it must drain its own pool.
static void checkLifetime(void) {
    const CGDirectDisplayID display = CGMainDisplayID();
    for (int i = 1; i <= 200; ++i) {
        void *raw = win_keys_session_create(win_keys_layout_generation());
        __unsafe_unretained WKDisplaySession *s = (__bridge WKDisplaySession *)raw;
        __weak WKDisplaySession *session = s;
        __weak NSPanel *panel;
        __weak NSView *box;
        __weak NSTextField *label;
        @autoreleasepool {
            s->destination = display;
            assert(win_keys_open_badge(s, 1));
            s->panel.alphaValue = 0;
            panel = s->panel;
            box = s->box;
            label = s->label;
            assert(win_keys_refresh_badge(s));
            assert(s->panel.visible && s->panel.ignoresMouseEvents);
            assert(!s->panel.keyWindow);
        }
        runTurns(0.01);
        win_keys_badge_will_switch(s, i % 2);
        if (i % 10 == 0) {
            // The animation settles after a delay or a boundary. No key is posted.
            runTurns(0.04);
            s->refresh.deadline = 0;
            assert(win_keys_refresh_badge(s));
        }
        win_keys_close_badge(s);
        win_keys_session_destroy(raw);
        runTurns(0.02);
        @autoreleasepool {
            assert(!session && !panel && !box && !label);
        }
        if (i == 1 || i % 50 == 0) {
            task_vm_info_data_t vm = {0};
            mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
            assert(task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&vm, &count) == KERN_SUCCESS);
            printf("%d sessions, 0 surviving views or sessions, footprint %.2f MiB\n",
                   i, vm.phys_footprint / 1048576.);
            fflush(stdout);
        }
    }
}

int main(int argc, char **argv) {
    assert(win_keys_prepare_badge());
    runTurns(0.1);
    if (argc == 2 && !strcmp(argv[1], "--stress"))
        checkLifetime();
    else
        checkGeometry();
    win_keys_stop_badge(true);
    assert(!displayAPI.library && !displayAPI.connection && !displayAPI.getWindow);
}

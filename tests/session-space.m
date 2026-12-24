#import "../src/macos/display_session.m"
#import "../src/macos/session_space.h"
#include <assert.h>
#import <ApplicationServices/ApplicationServices.h>

static unsigned warps;
static uint64_t atRelease;
static CGPoint location, expectedPoint;
static uint64_t fakeSpace(NSString *__strong *display) {
    if (!*display) *display = @"A";
    assert([*display isEqual:@"A"]);
    return atRelease;
}
static CGError warp(CGPoint point) {
    warps++;
    assert(CGPointEqualToPoint(point,expectedPoint));
    location = point;
    return kCGErrorSuccess;
}
@interface MockMouse : NSObject
@end
@implementation MockMouse
+ (NSUInteger)pressedMouseButtons { return 0; }
@end
@interface FakeScreen : NSObject
@end
@implementation FakeScreen
+ (BOOL)screensHaveSeparateSpaces { return YES; }
+ (NSArray *)screens { return @[[FakeScreen new]]; }
- (NSDictionary *)deviceDescription { return @{@"NSScreenNumber":@1}; }
@end
#define NSScreen FakeScreen
#define NSWorkspace FakeWorkspace
@interface FakeWorkspace : NSObject
@end
@implementation FakeWorkspace
+ (FakeWorkspace *)sharedWorkspace { return nil; }
- (NSRunningApplication *)frontmostApplication { return nil; }
@end
#define displayUUID(d) ((d) == 1 ? @"A" : @"B")
#define NSEvent MockMouse
#define inspectSpace fakeSpace
#define CGDisplayIsActive(display) true
#define CGDisplayBounds(display) CGRectMake(((int)(display)-1)*100,0,100,100)
#define CGEventGetLocation(event) location
#define CGWarpMouseCursorPosition warp
#import "../src/macos/spaces.m"
#undef inspectSpace
#undef NSScreen
#undef displayUUID
#undef NSWorkspace

static void selectCase(unsigned selected, CGFloat x, bool shouldWarp, bool changedSpace) {
    WKDisplaySession *s = [WKDisplaySession new];
    location = CGPointMake(x, 15);
    CGPoint saved = location;
    CGRect bounds = CGDisplayBounds(selected);
    expectedPoint = CGPointMake(CGRectGetMidX(bounds), CGRectGetMidY(bounds));
    atRelease = 2;
    warps = 0;
    int mode = win_keys_select_display(s, selected, bounds);
    if (shouldWarp && !warps) {
        fprintf(stderr,"FAIL: selected display active but pointer remains outside it\n");
        exit(1);
    }
    assert(mode == (shouldWarp ? 2 : 1));
    assert(warps == (unsigned)shouldWarp);
    assert(CGRectContainsPoint(bounds,location));
    assert(win_keys_step_safe(s));
    expectedPoint = saved;
    if (changedSpace) atRelease = 3;
    win_keys_end_step(s, false);
    assert(warps == (unsigned)shouldWarp * (changedSpace ? 1 : 2));
    assert(changedSpace || CGPointEqualToPoint(location, saved));
}

static void releaseCase(bool local, uint64_t final, bool moved, unsigned expected) {
    WKDisplaySession *s = [WKDisplaySession new];
    s->sourceDisplay = @"A";
    s->sourceSpace = 2;
    s->destination = 1;
    s->destinationBounds = CGRectMake(0,0,100,100);
    expectedPoint = s->origin = CGPointMake(11,12);
    s->localSelection = local;
    s->didWarp = !local;
    s->target = local ? s->origin : CGPointMake(50,50);
    location = moved ? CGPointMake(23,24) : s->target;
    atRelease = final;
    warps = 0;
    win_keys_end_step(s, true);
    assert(warps == expected);
    assert(!s->destination && !s->sourceSpace && !s->sourceDisplay);
    assert(!s->original && !s->windowID && !s->focusedWindow);
    assert(CGRectEqualToRect(s->destinationBounds, CGRectZero));
    assert(CGRectEqualToRect(s->sourceBounds, CGRectZero));
    assert(CGPointEqualToPoint(s->origin, CGPointZero) && CGPointEqualToPoint(s->target, CGPointZero));
}

// Simulate the two +1 AX references held during verification. Exercise
// cancellation, normal cleanup and the guard for partially initialized state.
static void checkAXLifetime(void) {
    AXUIElementRef probe = AXUIElementCreateApplication(getpid());
    assert(probe);
    CFIndex baseline = CFGetRetainCount(probe);
    for (int i = 0; i < 200; i++) {
        void *raw = win_keys_session_create(win_keys_layout_generation());
        __unsafe_unretained WKDisplaySession *s = (__bridge WKDisplaySession *)raw;
        s->focusedWindow = (AXUIElementRef)CFRetain(probe);
        s->pendingFocusWindow = (AXUIElementRef)CFRetain(probe);
        s->pendingFocusID = 42;
        assert(CFGetRetainCount(probe) == baseline + 2);
        if (i % 3 == 0) win_keys_cancel_focus(s);
        if (i % 3 == 1) forget(s);
        win_keys_session_destroy(raw);
        assert(CFGetRetainCount(probe) == baseline);
    }
    CFRelease(probe);
}

int main(int argc, char **argv) {
    @autoreleasepool {
        checkAXLifetime();
        NSDictionary *a = @{@"Display Identifier":@"A", @"Current Space":@{@"id64":@2}};
        NSDictionary *b = @{@"Display Identifier":@"B", @"Current Space":@{@"id64":@7}};
        NSDictionary *moved = @{@"Display Identifier":@"A", @"Current Space":@{@"id64":@3}};
        uint64_t initial = currentID(@[a,b], @"A");
        assert(initial == 2);
        assert(sameSpace(initial,currentID(@[b,a], @"A")));
        assert(!sameSpace(initial,currentID(@[b,moved], @"A")));
        assert(!sameSpace(initial,currentID(@[b], @"A")));
        assert(!sameSpace(initial,currentID(@[a,a], @"A")));
        assert(!sameSpace(0,0));
        selectCase(1, 150, true, false);
        selectCase(1, 150, true, true);
        selectCase(1, 15, false, false);
        selectCase(2, 15, true, false);
        selectCase(2, 150, true, false);
        releaseCase(false, 2, false, 1);
        releaseCase(false, 3, false, 0);
        releaseCase(false, 0, false, 0);
        releaseCase(false, 2, true, 0);
        releaseCase(true, 2, false, 0);
        releaseCase(true, 3, false, 0);
        if (argc > 1 && !strcmp(argv[1],"--live")) {
            prepareDisplayAPI();
            NSString *name = nil;
            uint64_t first = inspectSpace(&name);
            assert(sameSpace(first, inspectSpace(&name)));
            NSUInteger matches = 0;
            for (NSScreen *screen in NSScreen.screens) {
                if ([displayUUID([screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue]) isEqual:name]) matches++;
            }
            assert(matches == 1);
            releaseDisplayAPI();
            puts("Active display and current Space resolved");
        }
    }
}

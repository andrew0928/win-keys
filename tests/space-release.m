#import "../src/macos/display_session.m"
// Inject an on-screen window list and Accessibility frame. No real focus changes.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#include <assert.h>

static CGRect visible, focused;
static bool readable;
static CFArrayRef windowInfo(CGWindowListOption options, CGWindowID wid) {
    return CFBridgingRetain(@[@{@"kCGWindowIsOnscreen": @YES, @"kCGWindowNumber": @42,
        @"kCGWindowOwnerPID": @(getpid()), @"kCGWindowLayer": @0,
        @"kCGWindowBounds": CFBridgingRelease(CGRectCreateDictionaryRepresentation(visible))}]);
}

static AXError getAttribute(AXUIElementRef element, CFStringRef key, CFTypeRef *value) {
    if (!readable) return kAXErrorCannotComplete;
    if (CFEqual(key, kAXPositionAttribute))
        *value = AXValueCreate(kAXValueCGPointType, &focused.origin);
    else if (CFEqual(key, kAXSizeAttribute))
        *value = AXValueCreate(kAXValueCGSizeType, &focused.size);
    else return kAXErrorAttributeUnsupported;
    return kAXErrorSuccess;
}

@interface FakeApp : NSObject
@end
@implementation FakeApp
- (pid_t)processIdentifier { return getpid(); }
- (BOOL)isHidden { return NO; }
- (BOOL)isTerminated { return NO; }
@end

#define CGWindowListCopyWindowInfo windowInfo
#define AXUIElementCopyAttributeValue getAttribute
#import "../src/macos/spaces.m"

int main(void) {
    @autoreleasepool {
        WKDisplaySession *s = [WKDisplaySession new];
        s->destinationBounds = CGRectMake(0,0,1000,800);
        CGRect frame;
        NSMutableDictionary *candidate = [@{@"kCGWindowIsOnscreen":@YES,
            @"kCGWindowNumber":@42, @"kCGWindowLayer":@0,
            @"kCGWindowOwnerPID":@123, @"kCGWindowAlpha":@1,
            @"kCGWindowBounds":CFBridgingRelease(CGRectCreateDictionaryRepresentation(CGRectMake(10,20,500,500)))} mutableCopy];
        assert(eligibleWindow(s, candidate, &frame));
        assert(focusIdentityMatches(42,42,false));
        assert(!focusIdentityMatches(43,42,true));
        assert(focusIdentityMatches(0,42,true));
        assert(!focusIdentityMatches(0,42,false));
        assert(nearFrame(CGRectMake(10,20,500,500), CGRectMake(10.5,19.5,500.5,499.5)));
        assert(!nearFrame(CGRectMake(10,20,500,500), CGRectMake(12,20,500,500)));
        candidate[@"kCGWindowBounds"] = CFBridgingRelease(CGRectCreateDictionaryRepresentation(CGRectMake(10,20,1,1)));
        assert(!eligibleWindow(s, candidate, &frame));
        candidate[@"kCGWindowBounds"] = CFBridgingRelease(CGRectCreateDictionaryRepresentation(CGRectMake(10,20,500,500)));
        candidate[@"kCGWindowLayer"] = @3;
        assert(!eligibleWindow(s, candidate, &frame));
        candidate[@"kCGWindowLayer"] = @0;
        candidate[@"kCGWindowIsOnscreen"] = @NO;
        assert(!eligibleWindow(s, candidate, &frame));
        candidate[@"kCGWindowIsOnscreen"] = @YES;
        candidate[@"kCGWindowAlpha"] = @0;
        assert(!eligibleWindow(s, candidate, &frame));
        candidate[@"kCGWindowAlpha"] = @1;
        candidate[@"kCGWindowBounds"] = CFBridgingRelease(CGRectCreateDictionaryRepresentation(CGRectMake(950,20,500,500)));
        assert(!eligibleWindow(s, candidate, &frame));
        s->original = (id)[FakeApp new];
        s->windowID = @42;
        s->destinationBounds = CGRectMake(0,0,1000,800);
        s->focusedWindow = AXUIElementCreateApplication(getpid());
        readable = true;
        visible = CGRectMake(1100,50,500,500);
        focused = CGRectMake(100,50,500,500);
        if (originalVisible(s)) {
            fprintf(stderr,"FAIL: another visible window authorizes restoring the switched-away window\n");
            return 1;
        }
        focused = visible;
        assert(originalVisible(s));
        visible = focused = CGRectMake(100,50,500,500);
        assert(!originalVisible(s));
        visible = focused = CGRectMake(950,50,500,500);
        assert(!originalVisible(s));
        visible = focused = CGRectMake(-900,50,500,500);
        assert(originalVisible(s));
        readable = false;
        assert(!originalVisible(s));
        forget(s);
        assert(!originalVisible(s));
        puts("Space release focus guards passed");
    }
}

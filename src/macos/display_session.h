#pragma once
#import "space_row.h"

// Opaque to Rust. Only the owner on the main thread may hand this object
// to the synchronous badge and Space functions. No callback retains it.
@class WinKeysBadge;
@interface WKDisplaySession : NSObject {
@public
    WinKeysBadge *panel;
    NSView *box;
    NSTextField *label;
    SpaceRow shown;
    RowRefresh refresh;
    double nextRefresh;
    bool separate;
    uint64_t generation;

    NSRunningApplication *original;
    NSNumber *windowID;
    AXUIElementRef focusedWindow;
    CGPoint origin, target;
    CGDirectDisplayID destination;
    CGRect destinationBounds, sourceBounds;
    NSString *sourceDisplay, *destinationDisplay;
    uint64_t sourceSpace;
    bool localSelection, didWarp;
    AXUIElementRef pendingFocusWindow;
    CGWindowID pendingFocusID;
    pid_t pendingFocusPID;
    uint64_t pendingFocusSpace;
    bool pendingFocusDirect;
}
@end

uint64_t win_keys_layout_generation(void);
void win_keys_layout_changed(void);

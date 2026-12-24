#pragma once
#import <AppKit/AppKit.h>
#import "display_api.h"

// Unknown layouts have no neighbors. Never infer a move from posted keys.
typedef struct { NSUInteger left, right; } SpaceRow;

// A target filters intermediate snapshots only. Never paint it as a result.
typedef struct {
    uint64_t revision;
    SpaceRow target;
    double deadline;
    bool matched;
} RowRefresh;

static inline void beginArrow(RowRefresh *r, SpaceRow shown, bool right, double now) {
    ++r->revision;
    r->matched = false;
    if (now >= r->deadline) r->target = shown;
    if (right && r->target.right) {
        ++r->target.left;
        --r->target.right;
    } else if (!right && r->target.left) {
        --r->target.left;
        ++r->target.right;
    }
    // Bound the wait for a missing step. This never blocks key delivery.
    r->deadline = now + 1.2;
}

static inline bool acceptSnapshot(RowRefresh *r, uint64_t revision, SpaceRow row, double now) {
    if (revision != r->revision) return false;
    if (now < r->deadline) {
        // Without an initial layout there is no reliable target. Fall back
        // to the actual observation at the deadline, never a guessed row.
        bool match = (r->target.left || r->target.right) &&
                     row.left == r->target.left && row.right == r->target.right;
        bool stable = match && r->matched;
        r->matched = match;
        if (!stable) return false;
    }
    r->deadline = 0;
    return true;
}

static NSNumber *spaceID(id space) {
    if (![space isKindOfClass:NSDictionary.class]) return nil;
    NSNumber *value = space[@"id64"];
    return [value isKindOfClass:NSNumber.class] && value.longLongValue > 0 ? value : nil;
}

static SpaceRow parseRow(id snapshot, NSString *uuid) {
    SpaceRow empty = {0, 0};
    if (![snapshot isKindOfClass:NSArray.class] || !uuid.length) return empty;
    NSDictionary *match = nil;
    for (id entry in snapshot) {
        if (![entry isKindOfClass:NSDictionary.class]) return empty;
        if (![uuid isEqual:entry[@"Display Identifier"]]) continue;
        if (match) return empty;
        match = entry;
    }
    NSNumber *active = spaceID(match[@"Current Space"]);
    NSArray *spaces = match[@"Spaces"];
    if (!active || ![spaces isKindOfClass:NSArray.class] || spaces.count > 256) return empty;
    NSMutableSet *seen = [NSMutableSet set];
    NSUInteger index = NSNotFound;
    for (id space in spaces) {
        NSNumber *key = spaceID(space);
        if (!key || [seen containsObject:key]) return empty;
        if ([active isEqual:key]) index = seen.count;
        [seen addObject:key];
    }
    if (index == NSNotFound) return empty;
    return (SpaceRow){index, spaces.count - index - 1};
}

static inline SpaceRow readRow(CGDirectDisplayID display) {
    if (!displayAPI.connection || !displayAPI.copySpaces) return (SpaceRow){0,0};
    CFUUIDRef uuid = CGDisplayCreateUUIDFromDisplayID(display);
    if (!uuid) return (SpaceRow){0,0};
    NSString *name = CFBridgingRelease(CFUUIDCreateString(NULL, uuid));
    CFRelease(uuid);
    int cid = displayAPI.connection();
    return cid ? parseRow(CFBridgingRelease(displayAPI.copySpaces(cid)), name) : (SpaceRow){0,0};
}

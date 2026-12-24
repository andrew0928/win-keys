#pragma once
// S-11: read only the active menu-bar display and its current Space.
// Compare the same display UUID at both ends, even after the task moves focus.
#import <AppKit/AppKit.h>
#import "display_api.h"

static NSString *displayUUID(CGDirectDisplayID display) {
    CFUUIDRef uuid = CGDisplayCreateUUIDFromDisplayID(display);
    if (!uuid) return nil;
    NSString *name = CFBridgingRelease(CFUUIDCreateString(NULL, uuid));
    CFRelease(uuid);
    return name;
}

static uint64_t currentID(id snapshot, NSString *name) {
    if (!name.length || ![snapshot isKindOfClass:NSArray.class]) return 0;
    uint64_t found = 0;
    for (id entry in snapshot) {
        if (![entry isKindOfClass:NSDictionary.class]) return 0;
        if (![name isEqual:entry[@"Display Identifier"]]) continue;
        if (found) return 0;
        id current = entry[@"Current Space"];
        if (![current isKindOfClass:NSDictionary.class]) return 0;
        id number = current[@"id64"];
        if (![number isKindOfClass:NSNumber.class] || [number longLongValue] <= 0) return 0;
        found = [number unsignedLongLongValue];
    }
    return found;
}

static uint64_t inspectSpace(NSString *__strong *name) {
    if (!displayAPI.connection || !displayAPI.copySpaces || !displayAPI.copyActive) return 0;
    int cid = displayAPI.connection();
    if (!cid) return 0;
    if (!*name) *name = CFBridgingRelease(displayAPI.copyActive(cid));
    if (![*name isKindOfClass:NSString.class]) return 0;
    return currentID(CFBridgingRelease(displayAPI.copySpaces(cid)), *name);
}

static bool sameSpace(uint64_t initial, uint64_t final) {
    return initial && initial == final;
}

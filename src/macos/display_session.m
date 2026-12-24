#import "display_session.h"
#include <dlfcn.h>

#include <stdatomic.h>

static _Atomic uint64_t generation;

uint64_t win_keys_layout_generation(void) {
    return atomic_load(&generation);
}

void win_keys_layout_changed(void) {
    atomic_fetch_add(&generation, 1);
}

DisplayAPI displayAPI;

void prepareDisplayAPI(void) {
    @autoreleasepool {
        displayAPI.getWindow = dlsym(RTLD_DEFAULT, "_AXUIElementGetWindow");
        void *library = dlopen("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight", RTLD_LAZY);
        if (!library) return;
        displayAPI.library = library;
        displayAPI.connection = dlsym(library, "SLSMainConnectionID");
        displayAPI.copySpaces = dlsym(library, "SLSCopyManagedDisplaySpaces");
        displayAPI.copyActive = dlsym(library, "SLSCopyActiveMenuBarDisplayIdentifier");
    }
}

void releaseDisplayAPI(void) {
    void *library = displayAPI.library;
    displayAPI = (DisplayAPI){0};
    if (library) dlclose(library);
}

@implementation WKDisplaySession
- (void)dealloc {
    // AXUIElementRef is not managed by ARC. Never restore focus from dealloc.
    if (focusedWindow) CFRelease(focusedWindow);
    if (pendingFocusWindow) CFRelease(pendingFocusWindow);
}
@end

void *win_keys_session_create(uint64_t generation) {
    @autoreleasepool {
        WKDisplaySession *s = [WKDisplaySession new];
        if (!s) return NULL;
        s->generation = generation;
        return (__bridge_retained void *)s;
    }
}

void win_keys_session_destroy(void *raw) {
    @autoreleasepool {
        WKDisplaySession *s = (__bridge_transfer WKDisplaySession *)raw;
        (void)s;
    }
}

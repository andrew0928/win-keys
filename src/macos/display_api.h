// The main loop resolves optional symbols once, before accepting selections.
// These pointers never refer to a particular display, Space, or window.
#pragma once
#import <ApplicationServices/ApplicationServices.h>

typedef struct {
    void *library;
    int (*connection)(void);
    CFArrayRef (*copySpaces)(int);
    CFStringRef (*copyActive)(int);
    AXError (*getWindow)(AXUIElementRef, CGWindowID *);
} DisplayAPI;

extern DisplayAPI displayAPI;
void prepareDisplayAPI(void);
void releaseDisplayAPI(void);

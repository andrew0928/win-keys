#import "../src/macos/display_session.m"
#import "../src/macos/space_row.h"
#include <assert.h>

static void checkRefresh(void) {
    SpaceRow first = {0,2}, middle = {1,1}, last = {2,0};
    RowRefresh r = {0};
    beginArrow(&r, first, true, 1);
    uint64_t old = r.revision;
    beginArrow(&r, first, true, 1.2);
    assert(!acceptSnapshot(&r, old, last, 1.21));
    assert(!acceptSnapshot(&r, r.revision, first, 1.22));
    assert(!acceptSnapshot(&r, r.revision, middle, 1.23));
    assert(!acceptSnapshot(&r, r.revision, (SpaceRow){0,0}, 1.24));
    assert(!acceptSnapshot(&r, r.revision, last, 1.25));
    assert(acceptSnapshot(&r, r.revision, last, 1.29));
    // Boundary, then a rapid reversal.
    beginArrow(&r, last, true, 2);
    assert(!acceptSnapshot(&r, r.revision, last, 2.01));
    assert(acceptSnapshot(&r, r.revision, last, 2.05));
    beginArrow(&r, last, false, 3);
    beginArrow(&r, last, true, 3.1);
    assert(!acceptSnapshot(&r, r.revision, middle, 3.2));
    assert(!acceptSnapshot(&r, r.revision, last, 3.3));
    assert(acceptSnapshot(&r, r.revision, last, 3.34));
    // If macOS only accepts one step, converge to the actual position.
    beginArrow(&r, last, false, 4);
    beginArrow(&r, last, false, 4.1);
    assert(!acceptSnapshot(&r, r.revision, middle, 4.2));
    assert(acceptSnapshot(&r, r.revision, middle, 5.4));
    assert(acceptSnapshot(&r, r.revision, first, 5.5));
    // Early input without a baseline cannot safely identify a pre-switch row.
    beginArrow(&r, (SpaceRow){0,0}, true, 6);
    assert(!acceptSnapshot(&r, r.revision, middle, 6.1));
    assert(acceptSnapshot(&r, r.revision, last, 7.3));
    // A stale generation or a transient match cannot reshow the panel.
    beginArrow(&r, first, true, 8);
    assert(!acceptSnapshot(&r, r.revision, middle, 8.1));
    beginArrow(&r, first, true, 8.11);
    assert(!acceptSnapshot(&r, r.revision, last, 8.2));
    assert(!acceptSnapshot(&r, r.revision, middle, 8.3));
    assert(!acceptSnapshot(&r, r.revision, last, 8.4));
    assert(acceptSnapshot(&r, r.revision, last, 8.5));
}

int main(int argc, char **argv) {
    @autoreleasepool {
        checkRefresh();
        NSArray *spaces = @[@{@"id64":@7}, @{@"id64":@1, @"type":@4}, @{@"id64":@2}];
        NSMutableDictionary *sample = [@{@"Display Identifier":@"A", @"Spaces":spaces} mutableCopy];
        for (NSUInteger i = 0; i < 3; i++) {
            sample[@"Current Space"] = spaces[i];
            SpaceRow row = parseRow(@[@{@"Display Identifier":@"B"}, sample], @"A");
            assert(row.left == i && row.right == 2 - i);
        }
        assert(!parseRow(@[sample], @"B").left);
        NSArray *duplicate = @[sample, sample];
        assert(!parseRow(duplicate, @"A").left);
        for (id bad in @[@[], @[spaces[2], spaces[2]], @[spaces[1]], @[NSNull.null], @1]) {
            sample[@"Spaces"] = bad;
            SpaceRow row = parseRow(@[sample], @"A");
            assert(!row.left && !row.right);
        }
        if (argc == 2 && !strcmp(argv[1], "--live")) {
            prepareDisplayAPI();
            for (NSScreen *s in NSScreen.screens) {
                SpaceRow row = readRow([s.deviceDescription[@"NSScreenNumber"] unsignedIntValue]);
                printf("left=%lu right=%lu\n", row.left, row.right);
            }
            releaseDisplayAPI();
        }
    }
}

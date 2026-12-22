#import <AppKit/AppKit.h>


// Rune registers file drops on its regular windows, but its nonactivating
// overlay is a separate NSPanel. Register only Quick Capture's own window.
typedef void (*FileReceiver)(const char *const *, size_t);
@interface CatcherDrop : NSView <NSDraggingDestination>
@property(nonatomic) FileReceiver receive;
@end
@implementation CatcherDrop
- (NSView *)hitTest:(NSPoint)point { return nil; }
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)info {
    return info.draggingSourceOperationMask & NSDragOperationCopy;
}
- (BOOL)performDragOperation:(id<NSDraggingInfo>)info {
    NSArray *urls = [info.draggingPasteboard readObjectsForClasses:@[NSURL.class]
        options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
    if (!urls.count) return NO;
    const char **paths = calloc(urls.count, sizeof(*paths));
    if (!paths) return NO;
    size_t count = 0;
    for (NSURL *url in urls) {
        if (url.isFileURL && url.fileSystemRepresentation) paths[count++] = url.fileSystemRepresentation;
    }
    if (count) self.receive(paths, count);
    free(paths);
    return count > 0;
}
@end

void catcher_register_drop(int number, FileReceiver receive) {
    dispatch_async(dispatch_get_main_queue(), ^{
        NSWindow *window = [NSApp windowWithWindowNumber:number];
        if (!window.contentView) return;
        for (NSView *view in window.contentView.subviews) {
            if ([view isKindOfClass:CatcherDrop.class]) return;
        }
        CatcherDrop *drop = [CatcherDrop new];
        drop.receive = receive;
        drop.frame = window.contentView.bounds;
        drop.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        [window.contentView addSubview:drop];
        [drop registerForDraggedTypes:@[NSPasteboardTypeFileURL]];
    });
}

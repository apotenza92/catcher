#import <AppKit/AppKit.h>
#import <Sparkle/Sparkle.h>

// Rune tray events may arrive off the AppKit thread.
void catcher_update(bool manual) {
    dispatch_async(dispatch_get_main_queue(), ^{
        static SPUStandardUpdaterController *controller;
        if (!controller) {
            controller = [[SPUStandardUpdaterController alloc]
                initWithStartingUpdater:YES updaterDelegate:nil userDriverDelegate:nil];
        }
        if (manual) {
            [NSApp activate];
            [controller checkForUpdates:nil];
        }
    });
}

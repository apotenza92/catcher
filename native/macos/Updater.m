#import <AppKit/AppKit.h>
#import <Sparkle/Sparkle.h>

static SPUStandardUpdaterController *controller;

// Rune tray events may arrive off the AppKit thread.
void catcher_update(bool manual) {
    dispatch_async(dispatch_get_main_queue(), ^{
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

bool catcher_auto_updates(void) {
    if (NSThread.isMainThread && controller) {
        return controller.updater.automaticallyChecksForUpdates &&
               controller.updater.automaticallyDownloadsUpdates;
    }
    // Before Sparkle starts, use its saved preferences or the app defaults.
    NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
    for (NSString *key in @[@"SUEnableAutomaticChecks", @"SUAutomaticallyUpdate"]) {
        id value = [defaults objectForKey:key] ?: [NSBundle.mainBundle objectForInfoDictionaryKey:key];
        if (![value boolValue]) return false;
    }
    return true;
}

void catcher_set_auto_updates(bool enabled) {
    dispatch_async(dispatch_get_main_queue(), ^{
        controller.updater.automaticallyChecksForUpdates = enabled;
        controller.updater.automaticallyDownloadsUpdates = enabled;
    });
}

#import <ServiceManagement/ServiceManagement.h>
#import <Foundation/Foundation.h>

// Use the actual system registration, including changes in Login Items.
int catcher_login_status(void) {
    return (int)SMAppService.mainAppService.status;
}

bool catcher_login_set(bool enabled) {
    SMAppService *service = SMAppService.mainAppService;
    NSError *error = nil;
    BOOL ok = enabled ? [service registerAndReturnError:&error]
                      : [service unregisterAndReturnError:&error];
    if (!ok) NSLog(@"Catcher login item: %@", error.localizedDescription);
    return ok;
}

bool catcher_shortcut(const char *key) {
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    if ([prefs objectForKey:@(key)] == nil)
        return [@(key) isEqualToString:@"HyperEnabled"] ||
               [@(key) isEqualToString:@"QuickCaptureEnabled"] ||
               [@(key) isEqualToString:@"DictationEnabled"];
    return [prefs boolForKey:@(key)];
}

void catcher_remember(const char *key, bool enabled) {
    [NSUserDefaults.standardUserDefaults setBool:enabled forKey:@(key)];
}

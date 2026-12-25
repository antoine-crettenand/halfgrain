#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

extern void halfgrain_open_document(const char *path);

@interface HalfgrainDocuments : NSObject
@end

@implementation HalfgrainDocuments
- (void)openDocuments:(NSAppleEventDescriptor *)event reply:(NSAppleEventDescriptor *)reply {
    NSAppleEventDescriptor *items = [event paramDescriptorForKeyword:keyDirectObject];
    for (NSInteger i = 1; i <= items.numberOfItems; ++i) {
        NSURL *url = [[items descriptorAtIndex:i] coerceToDescriptorType:typeFileURL].fileURLValue;
        if (url.isFileURL) {
            halfgrain_open_document(url.fileSystemRepresentation);
        }
    }
}
@end

void halfgrain_set_window_srgb(NSView *view) {
    view.window.colorSpace = NSColorSpace.sRGBColorSpace;
}

void halfgrain_install_documents(void) {
    @autoreleasepool {
        [NSNotificationCenter.defaultCenter
            addObserverForName:NSApplicationWillFinishLaunchingNotification
            object:nil queue:nil usingBlock:^(NSNotification *notification) {
                static HalfgrainDocuments *handler;
                handler = [HalfgrainDocuments new];
                [NSAppleEventManager.sharedAppleEventManager
                    setEventHandler:handler andSelector:@selector(openDocuments:reply:)
                    forEventClass:kCoreEventClass andEventID:kAEOpenDocuments];
            }];
    }
}

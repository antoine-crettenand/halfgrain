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

@interface HalfgrainWindowTitle : NSTextField
@end

@implementation HalfgrainWindowTitle
- (NSView *)hitTest:(NSPoint)point {
    return nil;
}
@end

void halfgrain_configure_window(NSView *view) {
    NSWindow *window = view.window;
    window.colorSpace = NSColorSpace.sRGBColorSpace;

    NSView *titlebar = [window standardWindowButton:NSWindowCloseButton].superview;
    if (!titlebar) return;

    window.titleVisibility = NSWindowTitleHidden;
    NSTextField *title = [HalfgrainWindowTitle labelWithString:window.title];
    title.font = [NSFont titleBarFontOfSize:0];
    title.textColor = NSColor.windowFrameTextColor;
    title.alignment = NSTextAlignmentCenter;
    title.translatesAutoresizingMaskIntoConstraints = NO;
    [titlebar addSubview:title];
    [title.centerXAnchor constraintEqualToAnchor:titlebar.centerXAnchor].active = YES;
    [title.centerYAnchor constraintEqualToAnchor:titlebar.centerYAnchor].active = YES;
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

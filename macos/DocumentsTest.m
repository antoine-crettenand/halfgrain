#import "Documents.m"

static NSMutableArray<NSString *> *received;

void halfgrain_open_document(const char *path) {
    [received addObject:[[NSString stringWithUTF8String:path] precomposedStringWithCanonicalMapping]];
}

int main(void) {
    @autoreleasepool {
        received = [NSMutableArray array];
        NSArray *paths = @[@"/tmp/Genève 1.halfgrain", @"/tmp/image.png"];
        NSAppleEventDescriptor *files = [NSAppleEventDescriptor listDescriptor];
        for (NSString *path in paths) {
            NSURL *url = [NSURL fileURLWithPath:path isDirectory:NO];
            [files insertDescriptor:[NSAppleEventDescriptor descriptorWithFileURL:url] atIndex:0];
        }
        NSAppleEventDescriptor *event = [NSAppleEventDescriptor
            appleEventWithEventClass:kCoreEventClass eventID:kAEOpenDocuments
            targetDescriptor:nil returnID:kAutoGenerateReturnID transactionID:kAnyTransactionID];
        [event setParamDescriptor:files forKeyword:keyDirectObject];
        [[HalfgrainDocuments new] openDocuments:event reply:nil];

        return [received isEqualToArray:paths] ? 0 : 1;
    }
}

// Android video on the Mac: H.264 to IOSurface frames, and frames to a movie file.
#import <AVFoundation/AVFoundation.h>
#import <Foundation/Foundation.h>
#import <VideoToolbox/VideoToolbox.h>

typedef struct {
    CMVideoFormatDescriptionRef format;
    VTDecompressionSessionRef session;
} AndroidDecoder;

static void decoded(void *context, void *frame, OSStatus status, VTDecodeInfoFlags flags,
                    CVImageBufferRef image, CMTime pts, CMTime duration) {
    (void)context; (void)flags; (void)pts; (void)duration;
    if (status == noErr && image) *(CVPixelBufferRef *)frame = CVPixelBufferRetain(image);
}

void android_free(AndroidDecoder *d) {
    if (!d) return;
    if (d->session) {
        VTDecompressionSessionInvalidate(d->session);
        CFRelease(d->session);
    }
    if (d->format) CFRelease(d->format);
    free(d);
}

AndroidDecoder *android_decoder(const uint8_t *sps, size_t ns, const uint8_t *pps, size_t np) {
    @autoreleasepool {
        AndroidDecoder *d = calloc(1, sizeof(*d));
        if (!d) return NULL;
        const uint8_t *sets[] = {sps, pps};
        size_t sizes[] = {ns, np};
        if (CMVideoFormatDescriptionCreateFromH264ParameterSets(NULL, 2, sets, sizes, 4, &d->format)) {
            android_free(d);
            return NULL;
        }
        CMVideoDimensions size = CMVideoFormatDescriptionGetDimensions(d->format);
        if (size.width <= 0 || size.height <= 0 || size.width > 4096 || size.height > 4096) {
            android_free(d);
            return NULL;
        }
        // The video chip's own format: no conversion per frame, and 1.5 bytes a pixel instead of 4.
        NSDictionary *attrs = @{(id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange),
                                (id)kCVPixelBufferIOSurfacePropertiesKey: @{},
                                (id)kCVPixelBufferMetalCompatibilityKey: @YES};
        VTDecompressionOutputCallbackRecord cb = {decoded, NULL};
        if (VTDecompressionSessionCreate(NULL, d->format, NULL, (__bridge CFDictionaryRef)attrs, &cb, &d->session)) {
            android_free(d);
            return NULL;
        }
        VTSessionSetProperty(d->session, kVTDecompressionPropertyKey_RealTime, kCFBooleanTrue);
        return d;
    }
}

// Decodes one frame of length-prefixed NAL units. NULL when the frame is damaged.
CVPixelBufferRef android_frame(AndroidDecoder *d, uint8_t *bytes, size_t length) {
    CMBlockBufferRef block = NULL;
    CMSampleBufferRef sample = NULL;
    CVPixelBufferRef frame = NULL;
    if (CMBlockBufferCreateWithMemoryBlock(NULL, bytes, length, kCFAllocatorNull, NULL, 0, length, 0, &block)) return NULL;
    if (!CMSampleBufferCreateReady(NULL, block, d->format, 1, 0, NULL, 1, &length, &sample)) {
        // Synchronous decode keeps the borrowed block and callback pointer valid.
        VTDecompressionSessionDecodeFrame(d->session, sample, 0, &frame, NULL);
        CFRelease(sample);
    }
    CFRelease(block);
    return frame;
}

// Whether two decoded frames hold the same picture. Stops at the first row that differs.
bool android_same(CVPixelBufferRef a, CVPixelBufferRef b) {
    size_t planes = CVPixelBufferGetPlaneCount(a);
    if (planes != CVPixelBufferGetPlaneCount(b) || CVPixelBufferGetWidth(a) != CVPixelBufferGetWidth(b) || CVPixelBufferGetHeight(a) != CVPixelBufferGetHeight(b)) return false;
    if (CVPixelBufferLockBaseAddress(a, kCVPixelBufferLock_ReadOnly)) return false;
    bool same = !CVPixelBufferLockBaseAddress(b, kCVPixelBufferLock_ReadOnly);
    if (same) {
        for (size_t p = 0; same && p < planes; p++) {
            const uint8_t *x = CVPixelBufferGetBaseAddressOfPlane(a, p), *y = CVPixelBufferGetBaseAddressOfPlane(b, p);
            size_t dx = CVPixelBufferGetBytesPerRowOfPlane(a, p), dy = CVPixelBufferGetBytesPerRowOfPlane(b, p);
            // Luma has a byte a pixel; chroma has two for every second one.
            size_t row = CVPixelBufferGetWidthOfPlane(a, p) * (p ? 2 : 1);
            for (size_t i = 0; same && i < CVPixelBufferGetHeightOfPlane(a, p); i++) same = !memcmp(x + i * dx, y + i * dy, row);
        }
        CVPixelBufferUnlockBaseAddress(b, kCVPixelBufferLock_ReadOnly);
    }
    CVPixelBufferUnlockBaseAddress(a, kCVPixelBufferLock_ReadOnly);
    return same;
}

@interface CanopyMovie : NSObject
@property AVAssetWriter *writer;
@property AVAssetWriterInput *input;
@property AVAssetWriterInputPixelBufferAdaptor *frames;
@property CMTime start;
@property CMTime last;
@end
@implementation CanopyMovie
@end

static CMTime now(void) { return CMClockGetTime(CMClockGetHostTimeClock()); }

// Adds a frame at the current time. A turned phone's frames are fitted into the first frame's shape.
void android_movie_add(void *movie, CVPixelBufferRef frame) {
    @autoreleasepool {
        CanopyMovie *m = (__bridge CanopyMovie *)movie;
        CMTime at = now();
        if (!m.input.isReadyForMoreMediaData || CMTimeCompare(at, m.last) <= 0) return;
        if ([m.frames appendPixelBuffer:frame withPresentationTime:at]) m.last = at;
    }
}

// Starts a movie with the picture on screen now, so a still screen records too.
void *android_movie_start(const char *path, CVPixelBufferRef first) {
    @autoreleasepool {
        CanopyMovie *m = [CanopyMovie new];
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
        m.writer = [AVAssetWriter assetWriterWithURL:url fileType:AVFileTypeQuickTimeMovie error:nil];
        NSDictionary *settings = @{AVVideoCodecKey: AVVideoCodecTypeH264,
                                   AVVideoWidthKey: @(CVPixelBufferGetWidth(first) & ~1ul),
                                   AVVideoHeightKey: @(CVPixelBufferGetHeight(first) & ~1ul),
                                   AVVideoScalingModeKey: AVVideoScalingModeResizeAspect};
        m.input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:settings];
        m.input.expectsMediaDataInRealTime = YES;
        m.frames = [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:m.input sourcePixelBufferAttributes:nil];
        if (!m.writer || ![m.writer canAddInput:m.input]) return NULL;
        [m.writer addInput:m.input];
        if (![m.writer startWriting]) return NULL;
        m.start = now();
        m.last = kCMTimeNegativeInfinity;
        [m.writer startSessionAtSourceTime:m.start];
        void *movie = (void *)CFBridgingRetain(m);
        android_movie_add(movie, first);
        return movie;
    }
}

// Ends the movie now and waits until the file is written. 0 when it was saved. Frees `movie`.
int android_movie_finish(void *movie) {
    @autoreleasepool {
        CanopyMovie *m = CFBridgingRelease(movie);
        if (m.writer.status != AVAssetWriterStatusWriting) return 1;
        [m.input markAsFinished];
        [m.writer endSessionAtSourceTime:now()];
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        [m.writer finishWritingWithCompletionHandler:^{ dispatch_semaphore_signal(done); }];
        dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 20 * NSEC_PER_SEC));
        return m.writer.status == AVAssetWriterStatusCompleted ? 0 : 1;
    }
}

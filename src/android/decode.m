// VideoToolbox consumes length-prefixed NAL units. Keep decoded frames in IOSurface memory.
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
        NSDictionary *attrs = @{(id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA),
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

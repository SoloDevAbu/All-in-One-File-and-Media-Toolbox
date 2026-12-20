// Stable, narrow ABI for libavif. No allocation ownership crosses the boundary.
#include <avif/avif.h>

#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif

EXPORT int toolbox_avif_decode(const uint8_t *data, size_t size, uint8_t *rgba, size_t capacity,
                               uint32_t *layout, uint32_t limit)
{
    int ok = 0;
    avifDecoder *decoder = avifDecoderCreate();
    if (!decoder) return 0;
    avifImage *crop = NULL;
    decoder->codecChoice = AVIF_CODEC_CHOICE_DAV1D;
    decoder->maxThreads = 1;
    decoder->imageSizeLimit = limit;
    decoder->imageDimensionLimit = 16384;
    decoder->imageCountLimit = 1;
    decoder->ignoreExif = AVIF_TRUE;
    decoder->ignoreXMP = AVIF_TRUE;
    if (avifDecoderSetIOMemory(decoder, data, size) != AVIF_RESULT_OK ||
        avifDecoderParse(decoder) != AVIF_RESULT_OK || decoder->imageCount != 1 ||
        avifDecoderNextImage(decoder) != AVIF_RESULT_OK) goto done;

    const avifImage *image = decoder->image;
    layout[2] = (image->transformFlags & AVIF_TRANSFORM_IROT) ? image->irot.angle : 0;
    layout[3] = (image->transformFlags & AVIF_TRANSFORM_IMIR) ? image->imir.axis + 1 : 0;
    if (image->transformFlags & AVIF_TRANSFORM_CLAP) {
        avifCropRect rect;
        if (!avifCropRectFromCleanApertureBox(&rect, &image->clap, image->width, image->height, NULL)) goto done;
        crop = avifImageCreateEmpty();
        if (!crop || avifImageSetViewRect(crop, image, &rect) != AVIF_RESULT_OK) goto done;
        image = crop;
    }
    if (!image->width || !image->height || image->width > 16384 || image->height > 16384 ||
        (size_t)image->width * image->height * 4 != capacity) goto done;
    layout[0] = image->width;
    layout[1] = image->height;
    avifRGBImage pixels;
    avifRGBImageSetDefaults(&pixels, image);
    pixels.depth = 8;
    pixels.format = AVIF_RGB_FORMAT_RGBA;
    pixels.pixels = rgba;
    pixels.rowBytes = image->width * 4;
    ok = avifImageYUVToRGB(image, &pixels) == AVIF_RESULT_OK;
done:
    if (crop) avifImageDestroy(crop);
    avifDecoderDestroy(decoder);
    return ok;
}

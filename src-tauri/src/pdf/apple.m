// Synchronous, file-only PDFKit bridge. No PDFView, actions, or URL handlers.
// Retain one document per Rust reader. Keep worker autorelease pools local
// even in 10,000-page operations. No Objective-C exception may cross the ABI.
#if __has_include(<PDFKit/PDFKit.h>)
#import <PDFKit/PDFKit.h>
#else
#import <Quartz/Quartz.h>
#endif
#import <dispatch/dispatch.h>
#import <dlfcn.h>
#include <stdbool.h>

#define TRY @autoreleasepool { @try
#define END(value) @catch (NSException *exception) { return value; } }

static Class documentClass(void) {
    static dispatch_once_t once;
    static Class cls;
    dispatch_once(&once, ^{
        // PDFKit lives inside Quartz on macOS. Load it only on first use.
        if (dlopen("/System/Library/Frameworks/PDFKit.framework/PDFKit", RTLD_LOCAL | RTLD_LAZY) ||
            dlopen("/System/Library/Frameworks/Quartz.framework/Frameworks/PDFKit.framework/PDFKit",
                   RTLD_LOCAL | RTLD_LAZY)) {
            cls = NSClassFromString(@"PDFDocument");
        }
    });
    return cls;
}

static PDFDocument *doc(const void *ptr) { return (__bridge PDFDocument *)ptr; }

void *tb_pdf_open(const char *path, const uint8_t *password, size_t length) {
    TRY {
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
        PDFDocument *pdf = [[documentClass() alloc] initWithURL:url];
        if (!pdf) return NULL;
        if (pdf.isLocked) {
            NSString *key = [[NSString alloc] initWithBytes:password length:length
                                                   encoding:NSUTF8StringEncoding];
            if (!key || ![pdf unlockWithPassword:key] || pdf.isLocked) return NULL;
        }
        return (__bridge_retained void *)pdf;
    } END(NULL)
}

void tb_pdf_release(void *ptr) {
    TRY {
        CFRelease(ptr);
    } END((void)0)
}

int tb_pdf_count(const void *ptr) {
    TRY {
        NSUInteger n = doc(ptr).pageCount;
        return n <= INT_MAX ? (int)n : 0;
    } END(0)
}

bool tb_pdf_encrypted(const void *ptr) {
    TRY { return doc(ptr).isEncrypted; } END(true)
}

// Traverse field dictionaries, including inherited /FT and nested widgets.
// Ambiguous, cyclic or excessive structures require confirmation.
static bool hasSignature(CGPDFArrayRef fields, bool inherited, int depth, size_t *budget) {
    if (depth > 32) return true;
    for (size_t i = 0; i < CGPDFArrayGetCount(fields); ++i) {
        if (!*budget) return true;
        --*budget;
        CGPDFDictionaryRef field, value;
        CGPDFObjectRef range;
        if (!CGPDFArrayGetDictionary(fields, i, &field)) return true;
        const char *type = NULL;
        bool sig = CGPDFDictionaryGetName(field, "FT", &type) ? !strcmp(type, "Sig") : inherited;
        if (CGPDFDictionaryGetDictionary(field, "V", &value) &&
            (sig || CGPDFDictionaryGetObject(value, "ByteRange", &range))) return true;
        CGPDFArrayRef kids;
        if (CGPDFDictionaryGetArray(field, "Kids", &kids) &&
            hasSignature(kids, sig, depth + 1, budget)) return true;
    }
    return false;
}

bool tb_pdf_signed(const void *ptr) {
    TRY {
        CGPDFDocumentRef pdf = doc(ptr).documentRef;
        if (!pdf) return true;
        CGPDFDictionaryRef root = CGPDFDocumentGetCatalog(pdf), form, perms;
        if (!root || CGPDFDictionaryGetDictionary(root, "Perms", &perms)) return true;
        if (!CGPDFDictionaryGetDictionary(root, "AcroForm", &form)) return false;
        CGPDFInteger flags;
        if (CGPDFDictionaryGetInteger(form, "SigFlags", &flags) && (flags & 1)) return true;
        CGPDFArrayRef fields;
        size_t budget = 100000;
        return CGPDFDictionaryGetArray(form, "Fields", &fields) &&
               hasSignature(fields, false, 0, &budget);
    } END(true)
}

bool tb_pdf_size(const void *ptr, int i, double *width, double *height) {
    TRY {
        PDFPage *page = [doc(ptr) pageAtIndex:i];
        if (!page) return false;
        CGRect bounds = [page boundsForBox:kPDFDisplayBoxCropBox];
        bool swap = page.rotation % 180 != 0;
        *width = swap ? bounds.size.height : bounds.size.width;
        *height = swap ? bounds.size.width : bounds.size.height;
        return true;
    } END(false)
}

// Newly allocated NUL-terminated UTF-8. A null key requests page text.
char *tb_pdf_string(const void *ptr, int i, const char *key) {
    TRY {
        NSString *s = nil;
        if (key) {
            CGPDFDocumentRef pdf = doc(ptr).documentRef;
            CGPDFDictionaryRef info = pdf ? CGPDFDocumentGetInfo(pdf) : NULL;
            CGPDFStringRef value;
            if (info && CGPDFDictionaryGetString(info, key, &value)) {
                s = CFBridgingRelease(CGPDFStringCopyTextString(value));
                if (s.length > 4096) s = [s substringToIndex:4096];
            }
        } else {
            PDFPage *page = [doc(ptr) pageAtIndex:i];
            if (!page || page.numberOfCharacters > 1000000) return NULL;
            s = page.string;
            if (s.length > 1000000) return NULL;
        }
        const char *utf8 = (s ?: @"").UTF8String;
        return utf8 ? strdup(utf8) : NULL;
    } END(NULL)
}

void tb_pdf_free(char *s) { free(s); }

static bool draw(CGPDFPageRef page, uint8_t *pixels, int w, int h) {
    if (!page) return false;
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    if (!space) return false;
    CGContextRef c = CGBitmapContextCreate(pixels, w, h, 8, 4 * w, space,
        kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(space);
    if (!c) return false;
    @try {
        CGRect box = CGRectMake(0, 0, w, h);
        CGContextSetRGBFillColor(c, 1, 1, 1, 1);
        CGContextFillRect(c, box);
        CGContextConcatCTM(c, CGPDFPageGetDrawingTransform(page, kCGPDFCropBox, box, 0, false));
        CGContextDrawPDFPage(c, page);
    } @finally {
        CGContextRelease(c);
    }
    return true;
}

bool tb_pdf_draw(const void *ptr, int i, uint8_t *pixels, int w, int h) {
    TRY { return draw([doc(ptr) pageAtIndex:i].pageRef, pixels, w, h); } END(false)
}

bool tb_pdf_image(const uint8_t *bytes, size_t length, uint8_t *pixels, int w, int h) {
    TRY {
        CGDataProviderRef data = CGDataProviderCreateWithData(NULL, bytes, length, NULL);
        if (!data) return false;
        CGPDFDocumentRef pdf = CGPDFDocumentCreateWithProvider(data);
        CGDataProviderRelease(data);
        if (!pdf) return false;
        @try {
            return draw(CGPDFDocumentGetPage(pdf, 1), pixels, w, h);
        } @finally {
            CGPDFDocumentRelease(pdf);
        }
    } END(false)
}

void *tb_pdf_new(void) {
    TRY { return (__bridge_retained void *)[[documentClass() alloc] init]; } END(NULL)
}

bool tb_pdf_append(void *out, const void *src, int number, int turn, double w, double h) {
    TRY {
        PDFPage *page;
        if (number) {
            page = [[doc(src) pageAtIndex:number - 1] copy];
        } else {
            page = [[NSClassFromString(@"PDFPage") alloc] init];
            [page setBounds:CGRectMake(0, 0, w, h) forBox:kPDFDisplayBoxMediaBox];
            [page setBounds:CGRectMake(0, 0, w, h) forBox:kPDFDisplayBoxCropBox];
        }
        if (!page) return false;
        if (turn) page.rotation = (page.rotation + turn) % 360;
        [doc(out) insertPage:page atIndex:doc(out).pageCount];
        return true;
    } END(false)
}

bool tb_pdf_save(const void *out, const char *path) {
    TRY {
        return [doc(out) writeToFile:[NSString stringWithUTF8String:path]];
    } END(false)
}

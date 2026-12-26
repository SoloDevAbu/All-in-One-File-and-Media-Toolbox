#import <AppKit/AppKit.h>

void tb_window_alpha(void *window, double alpha) {
    [(__bridge NSWindow *)window setAlphaValue:alpha];
}

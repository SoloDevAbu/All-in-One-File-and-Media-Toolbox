# Load after the pinned FFmpeg Makefile. Use its actual tool objects and flags.
# The archives are inputs to ONE replaceable dylib. Neither CLI links them.
ifneq ($(filter-out %.a,$(FF_DEP_LIBS)),)
$(error Apple runtime must link static FFmpeg archives, got $(FF_DEP_LIBS))
endif
tool_objects := $(sort $(OBJS-ffmpeg) $(OBJS-ffprobe))
media_lib := $(LIBDIR)/libtoolbox-media.dylib
platform_libs := $(filter-out -lavdevice -lavfilter -lavformat -lavcodec -lswresample -lswscale -lavutil,$(FF_EXTRALIBS))

.PHONY: apple-runtime
apple-runtime: $(tool_objects) $(FF_DEP_LIBS)
	mkdir -p "$(BINDIR)" "$(LIBDIR)"
	# Limit the exported interface to the intersection of the tools' imports
	# and the libraries' definitions. Link errors catch any missing imports.
	nm -uj $(tool_objects) > toolbox-imports
	nm -gjU $(FF_DEP_LIBS) > toolbox-defs
	LC_ALL=C sort -u -o toolbox-imports toolbox-imports
	LC_ALL=C sort -u -o toolbox-defs toolbox-defs
	LC_ALL=C comm -12 toolbox-defs toolbox-imports > toolbox-exports
	grep -qx _avcodec_version toolbox-exports
	$(LD) $(LDFLAGS) -flto -Wl,-dead_strip_dylibs -dynamiclib -Wl,-install_name,@rpath/libtoolbox-media.dylib \
	    -Wl,-exported_symbols_list,toolbox-exports -o "$(media_lib)" \
	    $(foreach lib,$(FF_DEP_LIBS),-Wl,-force_load,$(lib)) $(platform_libs)
	$(LD) $(LDFLAGS) -flto -Wl,-dead_strip_dylibs -o "$(BINDIR)/ffmpeg" $(OBJS-ffmpeg) "$(media_lib)" $(platform_libs) $(EXTRALIBS-ffmpeg)
	$(LD) $(LDFLAGS) -flto -Wl,-dead_strip_dylibs -o "$(BINDIR)/ffprobe" $(OBJS-ffprobe) "$(media_lib)" $(platform_libs) $(EXTRALIBS-ffprobe)

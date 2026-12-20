toolbox_base=/workspace/.toolbox
export CARGO_HOME="$toolbox_base/cargo"
export RUSTUP_HOME="$toolbox_base/rustup"
export XDG_CACHE_HOME="$toolbox_base/cache"
export XDG_DATA_HOME="$toolbox_base/data"
export XDG_CONFIG_HOME="$toolbox_base/config"
export npm_config_cache="$toolbox_base/npm"
toolbox_usr="$toolbox_base/sysroot/usr"
toolbox_lib="$toolbox_usr/lib/x86_64-linux-gnu"
export PATH="$toolbox_usr/bin:$CARGO_HOME/bin:$PATH"
export PKG_CONFIG_PATH="$toolbox_lib/pkgconfig:$toolbox_usr/share/pkgconfig"
export LIBRARY_PATH="$toolbox_lib" LD_LIBRARY_PATH="$toolbox_lib"
export PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH=/usr/bin/chromium
if command -v soffice >/dev/null; then export TOOLBOX_OFFICE="$(command -v soffice)"; fi

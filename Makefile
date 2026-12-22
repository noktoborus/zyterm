# The application identifier, which is what a desktop names the program by:
# the desktop entry, the icon and the `app_id` the window carries are one name,
# or the desktop shows the program twice and with the wrong icon.
ID = ru.styxheim.zyterm

PREFIX ?= /usr/local
BINDIR = $(DESTDIR)$(PREFIX)/bin
PLUGINS = console containers serial
PLUGIN_ARGS = $(foreach plugin,$(PLUGINS),--example zyt_$(plugin))
PLUGINDIR = $(BINDIR)/zyterm-plugins
APPDIR = $(DESTDIR)$(PREFIX)/share/applications
ICONDIR = $(DESTDIR)$(PREFIX)/share/icons/hicolor
# Where a file manager is told that this program opens a folder. KDE reads an
# entry of its own and puts the item straight in the context menu; GNOME Files
# has no such file and takes an extension instead.
KIODIR = $(DESTDIR)$(PREFIX)/share/kio/servicemenus
NAUTILUSDIR = $(DESTDIR)$(PREFIX)/share/nautilus-python/extensions
OSCDIR = $(DESTDIR)$(PREFIX)/share/zyterm/osc
SCRIPTDIR = $(DESTDIR)$(PREFIX)/share/zyterm/scripts

# The scripts a transfer is, and the shell they send. They are read at run
# time and not built in, so they are installed beside the program and found
# there: `scripts/` under the shared directory of the application is the third
# of the four places a script may stand.
SCRIPTS = $(shell find scripts -type f \( -name '*.lua' -o -name '*.sh' -o -name 'Manifest.yaml' \))

# There are two builds and an install for each, so which one goes on the
# machine is said out loud rather than decided by whichever ran last.
#
# cargo-pgo names the target triple itself, which is what keeps the profiling
# flags off the build scripts, so `build-pgo` lands under that triple while
# `build` writes to target/release. The two never tread on one another.
HOST = $(shell rustc -vV | sed -n 's/^host: //p')
BUILD_DIR ?= $(or $(CARGO_TARGET_DIR),target)
ARTIFACT_DIR ?= dist/$(or $(TARGET),$(HOST))
CARGO_FLAGS ?=
RELEASE = cargo build --locked --release --target-dir "$(BUILD_DIR)" $(if $(TARGET),--target $(TARGET)) $(CARGO_FLAGS)
DIR = $(BUILD_DIR)/$(if $(TARGET),$(TARGET)/)release
PGODIR = $(BUILD_DIR)/$(HOST)/release
.DEFAULT_GOAL := build

.PHONY: plugins version build build-pgo install install-pgo uninstall

# The version is declared once, under `[workspace.package]`, and repeated by
# every path dependency that names it. The script is what keeps the ten lines
# saying one thing; it commits nothing.
version:
	@test -n "$(VERSION)" || { echo "say which: make version VERSION=<x.y.z>"; exit 1; }
	tools/version.sh $(VERSION)

ifneq ($(or $(findstring windows,$(TARGET)),$(filter Windows_NT,$(OS))),)
EXE = .exe
PLUGIN_FILE = zyt_$$plugin.dll
else
PLUGIN_FILE = libzyt_$$plugin.so
endif

define stage_plugins
	set -e; for plugin in $(PLUGINS); do \
		dir="$(1)/zyterm-plugins/$$plugin"; mkdir -p "$$dir"; \
		install -m644 plugins/$$plugin/plugin.json "$$dir/plugin.json"; \
		install -m755 "$(1)/examples/$(PLUGIN_FILE)" "$$dir/$(PLUGIN_FILE)"; \
	done
endef

plugins:
	cargo build --locked $(PLUGIN_ARGS)
	$(call stage_plugins,$(or $(CARGO_TARGET_DIR),target)/debug)

build:
	$(RELEASE) --bins $(PLUGIN_ARGS)
	$(RELEASE) -p zyt-script
	$(call stage_plugins,$(DIR))

check: plugins
	cargo fmt --all --check
	cargo clippy --locked --workspace --all-targets
	cargo build --locked --workspace
	cargo test --locked --workspace
	cargo audit
	tools/inventory.sh deps

.PHONY: check export
export: build
	mkdir -p "$(ARTIFACT_DIR)"
	install -m755 "$(DIR)/zyterm$(EXE)" "$(DIR)/zyt-script$(EXE)" "$(DIR)/zyt-plugin-test$(EXE)" "$(ARTIFACT_DIR)/"
	cp -R "$(DIR)/zyterm-plugins" "$(ARTIFACT_DIR)/"

build-pgo: plugins
	cargo pgo test -- --workspace --no-fail-fast || true
	cargo pgo optimize build -- --bin zyterm $(PLUGIN_ARGS)
	cargo pgo optimize build -- -p zyt-script --bin zyt-script
	$(call stage_plugins,$(PGODIR))

# One body, two sources. `install` takes what `build` left in target/release
# and `install-pgo` what `build-pgo` left under the target triple, so which
# binary goes on the machine is named rather than decided by whichever build
# ran last. Neither of them builds anything, and each says which build it
# wants when that build is not there.
install:     FROM = $(DIR)
install:     WANT = build
install-pgo: FROM = $(PGODIR)
install-pgo: WANT = build-pgo

SUDO = $(if $(DESTDIR),,sudo)
install install-pgo:
	@test -x $(FROM)/zyterm || { echo "run 'make $(WANT)' first: the binaries are taken from $(FROM)"; exit 1; }
	set -e; for plugin in $(PLUGINS); do \
		$(SUDO) install -Dm755 $(FROM)/examples/libzyt_$$plugin.so $(PLUGINDIR)/$$plugin/libzyt_$$plugin.so; \
		$(SUDO) install -Dm644 plugins/$$plugin/plugin.json $(PLUGINDIR)/$$plugin/plugin.json; \
	done
	$(SUDO) install -Dm755 $(FROM)/zyterm $(BINDIR)/zyterm
	$(SUDO) install -Dm755 $(FROM)/zyt-script $(BINDIR)/zyt-script
	$(SUDO) install -Dm644 assets/$(ID).desktop $(APPDIR)/$(ID).desktop
	$(SUDO) install -Dm644 assets/$(ID).open.desktop $(KIODIR)/$(ID).open.desktop
	$(SUDO) install -Dm644 assets/nautilus/zyterm.py $(NAUTILUSDIR)/zyterm.py
	$(SUDO) install -Dm644 assets/icon.svg $(ICONDIR)/scalable/apps/$(ID).svg
	$(SUDO) install -Dm644 assets/icon.png $(ICONDIR)/256x256/apps/$(ID).png
	$(SUDO) install -Dm644 assets/osc/osc133-bash.sh $(OSCDIR)/osc133-bash.sh
	for file in $(SCRIPTS); do \
		$(SUDO) install -Dm644 $$file $(SCRIPTDIR)/$${file#scripts/}; \
	done
ifeq ($(DESTDIR),)
	sudo update-desktop-database $(APPDIR) 2>/dev/null || true
endif

uninstall:
	for plugin in $(PLUGINS); do \
		sudo rm -f $(PLUGINDIR)/$$plugin/libzyt_$$plugin.so $(PLUGINDIR)/$$plugin/plugin.json; \
		sudo rmdir $(PLUGINDIR)/$$plugin 2>/dev/null || true; \
	done
	sudo rmdir $(PLUGINDIR) 2>/dev/null || true
	sudo rm -f $(BINDIR)/zyterm
	sudo rm -f $(BINDIR)/zyt-script
	sudo rm -f $(APPDIR)/$(ID).desktop
	sudo rm -f $(KIODIR)/$(ID).open.desktop
	sudo rm -f $(NAUTILUSDIR)/zyterm.py
	sudo rm -f $(ICONDIR)/scalable/apps/$(ID).svg
	sudo rm -f $(ICONDIR)/256x256/apps/$(ID).png
	sudo rm -f $(OSCDIR)/osc133-bash.sh
	for file in $(SCRIPTS); do \
		sudo rm -f $(SCRIPTDIR)/$${file#scripts/}; \
	done
	sudo rmdir -p --ignore-fail-on-non-empty $(OSCDIR) 2>/dev/null || true
	find $(SCRIPTDIR) -depth -type d -exec sudo rmdir --ignore-fail-on-non-empty {} + 2>/dev/null || true
	sudo update-desktop-database $(APPDIR) 2>/dev/null || true

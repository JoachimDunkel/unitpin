APP_ID := io.github.joachimdunkel.UnitPin
PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(PREFIX)/share
ICONDIR = $(DATADIR)/icons/hicolor

.PHONY: check-deps build check test fmt release run-indicator verify install install-user uninstall uninstall-user autostart uninstall-autostart

check-deps:
	@pkg-config --exists gtk4 2>/dev/null || { \
		echo "error: GTK4 development files not found (pkg-config: gtk4)." >&2; \
		echo "On Debian/Ubuntu install the build dependencies with:" >&2; \
		echo "  sudo apt update && sudo apt install -y curl build-essential pkg-config libgtk-4-dev" >&2; \
		echo "See README.md (Requirements) for other distributions." >&2; \
		exit 1; }

build: check-deps
	cargo build

release: check-deps
	cargo build --release

check:
	cargo check

test:
	cargo test

fmt:
	cargo fmt

run-indicator:
	cargo run

verify: fmt check test

install: release
	install -Dm755 target/release/unitpin "$(DESTDIR)$(BINDIR)/unitpin"
	install -Dm644 data/$(APP_ID).desktop "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop"
	sed -i 's|^Exec=.*|Exec=$(BINDIR)/unitpin|' "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop"
	install -Dm644 data/icons/hicolor/scalable/apps/$(APP_ID).svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/$(APP_ID).svg"
	install -Dm644 data/icons/hicolor/48x48/apps/$(APP_ID).png "$(DESTDIR)$(DATADIR)/icons/hicolor/48x48/apps/$(APP_ID).png"
	install -Dm644 data/icons/hicolor/128x128/apps/$(APP_ID).png "$(DESTDIR)$(DATADIR)/icons/hicolor/128x128/apps/$(APP_ID).png"
	install -Dm644 data/icons/hicolor/256x256/apps/$(APP_ID).png "$(DESTDIR)$(DATADIR)/icons/hicolor/256x256/apps/$(APP_ID).png"
	install -Dm644 data/icons/hicolor/scalable/status/$(APP_ID).status-ok.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/$(APP_ID).status-ok.svg"
	install -Dm644 data/icons/hicolor/scalable/status/$(APP_ID).status-warning.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/$(APP_ID).status-warning.svg"
	install -Dm644 data/icons/hicolor/scalable/status/$(APP_ID).status-error.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/$(APP_ID).status-error.svg"
	install -Dm644 data/icons/hicolor/scalable/status/$(APP_ID).status-unknown.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/$(APP_ID).status-unknown.svg"
	install -Dm644 data/icons/hicolor/16x16/status/$(APP_ID).status-ok.png "$(DESTDIR)$(DATADIR)/icons/hicolor/16x16/status/$(APP_ID).status-ok.png"
	install -Dm644 data/icons/hicolor/16x16/status/$(APP_ID).status-warning.png "$(DESTDIR)$(DATADIR)/icons/hicolor/16x16/status/$(APP_ID).status-warning.png"
	install -Dm644 data/icons/hicolor/16x16/status/$(APP_ID).status-error.png "$(DESTDIR)$(DATADIR)/icons/hicolor/16x16/status/$(APP_ID).status-error.png"
	install -Dm644 data/icons/hicolor/16x16/status/$(APP_ID).status-unknown.png "$(DESTDIR)$(DATADIR)/icons/hicolor/16x16/status/$(APP_ID).status-unknown.png"
	gtk-update-icon-cache -f -t "$(DESTDIR)$(ICONDIR)" >/dev/null 2>&1 || true
	update-desktop-database "$(DESTDIR)$(DATADIR)/applications" >/dev/null 2>&1 || true

install-user: PREFIX := $(HOME)/.local
install-user: install

uninstall-user: PREFIX := $(HOME)/.local
uninstall-user: uninstall

uninstall:
	$(RM) "$(DESTDIR)$(BINDIR)/unitpin"
	$(RM) "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/$(APP_ID).svg"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/48x48/apps/$(APP_ID).png"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/128x128/apps/$(APP_ID).png"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/256x256/apps/$(APP_ID).png"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/$(APP_ID).status-ok.svg"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/$(APP_ID).status-warning.svg"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/$(APP_ID).status-error.svg"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/$(APP_ID).status-unknown.svg"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/16x16/status/$(APP_ID).status-ok.png"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/16x16/status/$(APP_ID).status-warning.png"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/16x16/status/$(APP_ID).status-error.png"
	$(RM) "$(DESTDIR)$(DATADIR)/icons/hicolor/16x16/status/$(APP_ID).status-unknown.png"
	gtk-update-icon-cache -f -t "$(DESTDIR)$(ICONDIR)" >/dev/null 2>&1 || true
	update-desktop-database "$(DESTDIR)$(DATADIR)/applications" >/dev/null 2>&1 || true

autostart:
	install -Dm644 data/$(APP_ID).desktop "$(HOME)/.config/autostart/$(APP_ID).desktop"
	sed -i 's|^Exec=.*|Exec=$(HOME)/.local/bin/unitpin|' "$(HOME)/.config/autostart/$(APP_ID).desktop"

uninstall-autostart:
	$(RM) "$(HOME)/.config/autostart/$(APP_ID).desktop"

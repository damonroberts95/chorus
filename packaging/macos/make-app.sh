#!/bin/sh
# Wrap the release binaries in a macOS application bundle.
#
# A bare binary has no Dock icon, and macOS will not grant notifications to a
# process with no bundle identifier (the window logs "not running from an app
# bundle" and skips them). The bundle carries both: the identifier is the
# window's APP_ID (crates/gui/src/platform/window_identity.rs) and the icon is
# the canonical one from packaging/linux (see packaging/ICONS.md).
#
# The three binaries go side by side in Contents/MacOS, because the window and
# the CLI look for the daemon beside themselves.
#
# Usage, from the repository root, after `cargo build --release`:
#
#     packaging/macos/make-app.sh [target-dir] [output-dir]
#
# Defaults: target/release and target/release.
#
# Signing: the bundle is signed ad hoc unless CODESIGN_IDENTITY names a
# certificate in the keychain (`security find-identity -v -p codesigning`).
# Ad hoc is enough to run, but macOS keys camera and microphone permission
# on the signature, and an ad-hoc signature changes with every build: each
# rebuild then looks like a new app and the camera quietly stops opening.
# Any stable certificate, even a self-signed local one, keeps the grant.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
target=${1:-"$root/target/release"}
out=${2:-"$target"}
app="$out/oxidezap.app"
# ICON=green bundles the green alternative (Settings > Appearance > App
# icon changes the Dock while the app runs; this is what Finder shows).
case "${ICON:-original}" in
    green) icon_source="$root/packaging/icons/oxidezap-green.png" ;;
    *) icon_source="$root/packaging/linux/org.oxidezap.client.local.png" ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/crates/gui/Cargo.toml" | head -n 1)

for binary in oxidezap oxidezapd; do
    if [ ! -x "$target/$binary" ]; then
        echo "missing $target/$binary: run cargo build --release --bin oxidezap --bin oxidezapd first" >&2
        exit 1
    fi
done

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
for binary in oxidezap oxidezapd oxidezap-cli; do
    if [ -x "$target/$binary" ]; then
        cp "$target/$binary" "$app/Contents/MacOS/"
    fi
done

# The icon set iconutil expects. The source is 460px, so the two largest
# sizes are scaled up from it; regenerate from a larger source to sharpen them.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
iconset="$work/AppIcon.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$icon_source" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$icon_source" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>oxidezap</string>
    <key>CFBundleDisplayName</key>
    <string>oxidezap</string>
    <key>CFBundleIdentifier</key>
    <string>org.oxidezap.client.local</string>
    <key>CFBundleExecutable</key>
    <string>oxidezap</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${version:-0.0.0}</string>
    <key>CFBundleVersion</key>
    <string>${version:-0.0.0}</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSMicrophoneUsageDescription</key>
    <string>Calls and voice notes use the microphone.</string>
    <key>NSCameraUsageDescription</key>
    <string>Video calls use the camera.</string>
    <key>CFBundleURLTypes</key>
    <array>
        <dict>
            <key>CFBundleURLName</key>
            <string>WhatsApp send links</string>
            <key>CFBundleURLSchemes</key>
            <array>
                <string>whatsapp</string>
            </array>
        </dict>
    </array>
</dict>
</plist>
PLIST

# The daemon inside first, then the bundle, under one identity: the daemon
# is the process that opens the camera and microphone (docs/gotchas.md).
identity=${CODESIGN_IDENTITY:--}
for binary in oxidezapd oxidezap-cli; do
    if [ -x "$app/Contents/MacOS/$binary" ]; then
        codesign --force --sign "$identity" --identifier "org.oxidezap.client.local.$binary" \
            "$app/Contents/MacOS/$binary"
    fi
done
codesign --force --sign "$identity" --identifier org.oxidezap.client.local "$app"

# Search keywords, so Spotlight finds the client by what it is a client for
# as well as by its own name. A metadata attribute on the bundle folder, set
# after signing; the signature does not cover it.
keywords=$(printf '%s' '<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><array><string>WhatsApp</string><string>Chorus</string><string>messages</string><string>chat</string></array></plist>' |
    plutil -convert binary1 -o - - | xxd -p | tr -d '\n')
xattr -wx com.apple.metadata:kMDItemKeywords "$keywords" "$app"

# The Dock and Finder cache a bundle's icon by path. A rebuild in place with a
# different ICON= kept showing the old picture whenever the app was not
# running; re-registering the bundle makes them read the new one.
touch "$app"
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
if [ -x "$lsregister" ]; then
    "$lsregister" -f "$app" || true
fi

echo "$app"

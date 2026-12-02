#!/usr/bin/env bash
# Build/package an isolated Linux source snapshot, never publish or install.
set -euo pipefail
if [[ $# != 2 ]]; then
    echo "usage: $0 TARGET_CACHE OUTPUT_DIR (run from isolated source copy)" >&2
    exit 2
fi
source_root=$(pwd -P)
cache=$(realpath -m "$1")
out=$(realpath -m "$2")
case "$cache/" in "$source_root/"*) echo "cache must be outside source snapshot" >&2; exit 2;; esac
case "$out/" in "$source_root/"*) echo "output must be outside source snapshot" >&2; exit 2;; esac
[[ ! -e .git && ! -e target ]] || { echo "refusing non-isolated source tree" >&2; exit 2; }
# Fail before an expensive release build when a minimal CI distro lacks
# packaging tools. Do not install dependencies implicitly.
for tool in cargo rustc realpath flock find sort xargs sha256sum cmp diff tar python3 xvfb-run xwd weston; do
    command -v "$tool" >/dev/null || { echo "missing packaging prerequisite: $tool" >&2; exit 2; }
done
python3 -c 'from PIL import Image' || { echo 'missing Python Pillow' >&2; exit 2; }
if [[ ${KORAL_BUILD_ARCH_PACKAGE:-0} == 1 ]]; then
    for tool in makepkg fakeroot bsdtar tic infocmp zstd pacman; do
        command -v "$tool" >/dev/null || { echo "missing Arch packaging prerequisite: $tool" >&2; exit 2; }
    done
    [[ $(id -u) != 0 ]] || { echo 'makepkg must run as non-root' >&2; exit 2; }
    (source packaging/aur/koral-bin-nightly/PKGBUILD; pacman -T "${depends[@]}") || {
        echo 'Arch package dependencies missing' >&2; exit 2;
    }
fi
mkdir -p "$cache" "$out"
exec 9>"$cache/koral-preview-build.lock"
flock -n 9 || { echo "preview build already running" >&2; exit 1; }
work=$(mktemp -d "$out/.pending.XXXXXXXX")
manifest() {
    find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum
}
manifest > "$work/SOURCE-SHA256SUMS"
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
export RUST_TEST_THREADS=${RUST_TEST_THREADS:-2}
export KORAL_REQUIRE_POSIX_SHELLS=1
cargo fmt --check 2>&1 | tee "$work/fmt.log"
cargo clippy --locked --all-targets --target-dir "$cache" -- -D warnings 2>&1 | tee "$work/clippy.log"
cargo test --release --locked --target-dir "$cache" --no-fail-fast 2>&1 | tee "$work/tests-release.log"
rm -f -- "$cache/release/koral"
cargo build --release --locked --target-dir "$cache"
manifest > "$work/source-after"
cmp "$work/SOURCE-SHA256SUMS" "$work/source-after"
bin="$cache/release/koral"
[[ -x "$bin" ]] || { echo "missing native executable" >&2; exit 1; }
mkdir "$work/stage"
cp "$bin" assets/koral.desktop assets/koral.svg assets/xterm-koral.terminfo LICENSE "$work/stage/"
version_output=$("$work/stage/koral" --version)
printf '%s\n' "$version_output"
display=${version_output#koral }
[[ "$version_output" == "koral $display" && "$display" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.]+)?$ ]] || { echo 'invalid executable version' >&2; exit 1; }
arch_version=${display//-/}
xvfb-run -a python3 scripts/smoke-linux-display.py --bin "$work/stage/koral" --evidence "$work/display"
manifest > "$work/source-after-validation"
cmp "$work/SOURCE-SHA256SUMS" "$work/source-after-validation"
tar --sort=name --owner=0 --group=0 --numeric-owner -C "$work/stage" \
    -czf "$work/koral-x86_64-linux-preview.tar.gz" koral koral.desktop koral.svg xterm-koral.terminfo LICENSE
mkdir "$work/archive-check"
tar -xzf "$work/koral-x86_64-linux-preview.tar.gz" -C "$work/archive-check"
diff -qr "$work/stage" "$work/archive-check"
# Validate the existing nightly binary recipe with the actual local archive.
# Keep the checked-in stable/nightly publication recipes untouched.
mkdir "$work/arch"
cp "$work/koral-x86_64-linux-preview.tar.gz" "$work/arch/koral-$display.tar.gz"
archive_hash=$(sha256sum "$work/arch/koral-$display.tar.gz" | cut -d' ' -f1)
sed -e "s|^_tag=.*|_tag=$display|" \
    -e "s|^pkgver=.*|pkgver=$arch_version|" \
    -e "s|^source=.*|source=('koral-$display.tar.gz')|" \
    -e "s|^sha256sums=.*|sha256sums=('$archive_hash')|" \
    -e "s|^options=.*|options=('!debug' '!strip')|" \
    packaging/aur/koral-bin-nightly/PKGBUILD > "$work/arch/PKGBUILD"
if [[ ${KORAL_BUILD_ARCH_PACKAGE:-0} == 1 ]]; then
    command -v makepkg >/dev/null
    (cd "$work/arch"; makepkg --cleanbuild --noconfirm)
    pkg=$(find "$work/arch" -maxdepth 1 -name '*.pkg.tar.zst' -print -quit)
    [[ -n "$pkg" ]]
    mkdir "$work/pkgcheck"
    bsdtar -xf "$pkg" -C "$work/pkgcheck"
    cmp "$work/stage/koral" "$work/pkgcheck/usr/bin/koral"
    cmp "$work/stage/koral.desktop" "$work/pkgcheck/usr/share/applications/koral.desktop"
    cmp "$work/stage/koral.svg" "$work/pkgcheck/usr/share/icons/hicolor/scalable/apps/koral.svg"
    cmp "$work/stage/LICENSE" "$work/pkgcheck/usr/share/licenses/koral-bin-nightly/LICENSE"
    grep -Fx "pkgname = koral-bin-nightly" "$work/pkgcheck/.PKGINFO"
    grep -Fx "pkgver = $arch_version-1" "$work/pkgcheck/.PKGINFO"
    grep -Fx 'arch = x86_64' "$work/pkgcheck/.PKGINFO"
    grep -Fx 'license = GPL-3.0-only' "$work/pkgcheck/.PKGINFO"
    (
        source "$work/arch/PKGBUILD"
        for dependency in "${depends[@]}"; do
            grep -Fx "depend = $dependency" "$work/pkgcheck/.PKGINFO"
        done
    )
    TERMINFO="$work/pkgcheck/usr/share/terminfo" infocmp xterm-koral >/dev/null
    cp "$pkg" "$work/"
fi
(
    cd "$work"
    sha256sum koral-x86_64-linux-preview.tar.gz
    for file in *.pkg.tar.zst; do [[ ! -f "$file" ]] || sha256sum "$file"; done
) > "$work/SHA256SUMS"
python3 - "$work" "$display" <<'PY'
import hashlib, json, pathlib, subprocess, sys
work = pathlib.Path(sys.argv[1])
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
receipt = {
    "version": sys.argv[2],
    "claim": "local unsigned native build from byte-checked isolated source copy",
    "sourceManifestSha256": sha(work / "SOURCE-SHA256SUMS"),
    "executableSha256": sha(work / "stage/koral"),
    "validation": {
        "profile": "release",
        "fmtLogSha256": sha(work / "fmt.log"),
        "clippyLogSha256": sha(work / "clippy.log"),
        "testsLogSha256": sha(work / "tests-release.log"),
        "displayResultSha256": sha(work / "display/result.json"),
        "displayScope": "Xvfb X11 and nested Weston, not physical desktop",
    },
    "rustc": subprocess.check_output(["rustc", "-Vv"], text=True),
    "cargo": subprocess.check_output(["cargo", "-V"], text=True).strip(),
    "artifacts": [{"file": p.name, "sha256": sha(p)} for p in sorted(work.glob("*.tar.*"))],
    "archPackageBuilt": bool(list(work.glob("*.pkg.tar.zst"))),
}
(work / "provenance.json").write_text(json.dumps(receipt, indent=2) + "\n")
PY
(cd "$work"; sha256sum -c SHA256SUMS)
# Each invocation has its own immutable output directory; old previews remain.
final="$out/preview-$(basename "$work" | cut -d. -f3)"
mv "$work" "$final"
printf 'LINUX_PREVIEW=%s\n' "$final"

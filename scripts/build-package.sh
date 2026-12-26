#!/bin/bash
# Build both packages from this checkout's last commit, in one folder that is used again each time
# (default ~/.cache/andalus-build/package; ANDALUS_BUILD=<dir>), never in /tmp: that is memory on
# most systems, and one build takes about 1 GB.
# Nothing is packaged unless `andalus data check` and the tests pass (check() in the PKGBUILD).
#   scripts/build-package.sh [folder for the packages]     default ~/Downloads/andalus-<version>
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
build=$(realpath -m "${ANDALUS_BUILD:-${XDG_CACHE_HOME:-$HOME/.cache}/andalus-build}/package")
version=$(sed -n 's/^pkgver=//p' packaging/arch/PKGBUILD)
out=$(realpath -m "${1:-$HOME/Downloads/andalus-$version}")
branch=$(git symbolic-ref --short HEAD)
[ -z "$(git status --porcelain)" ] || echo "note: uncommitted changes are not in the package" >&2
mkdir -p "$build" "$out"
for d in "$build" "$out"; do
  case $(stat -f -c %T "$d") in tmpfs|ramfs) echo "$d lies in memory; choose a folder on a disk" >&2; exit 1 ;; esac
done
# one build at a time in this folder
exec 9>"$build/lock"
flock -n 9 || { echo "another build is using $build" >&2; exit 1; }
# half-made packages go, however this ends; what cargo has compiled stays for the next build
trap 'rm -rf "$build/new" "$build/work/andalus/pkg"' EXIT
rm -rf "$build/new"
mkdir -p "$build"/{new,src,work}
cd packaging/arch
BUILDDIR=$build/work SRCDEST=$build/src PKGDEST=$build/new ANDALUS_SRC="git+file://$repo#branch=$branch" makepkg -f
cd "$build/new"
sha256sum ./*.pkg.tar.zst | sed 's|\./||' > SHA256SUMS
mv -f ./*.pkg.tar.zst SHA256SUMS "$out/"
echo "packages in $out"

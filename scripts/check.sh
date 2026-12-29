#!/bin/bash
# Every check of the project, the same here and on GitHub (.github/workflows/check.yml). It installs
# nothing and changes nothing outside cargo's target folder.
#   scripts/check.sh            all of them
#   scripts/check.sh files      scripts, language of the terminal, package description, data
#   scripts/check.sh lint       clippy: a likely mistake is an error, style is only shown
#   scripts/check.sh tests      the tests
# ANDALUS_CARGO="--offline -j6": more words for cargo.
set -euo pipefail
cd "$(dirname "$0")/.."
export ANDALUS_DATA=$PWD/data
read -ra more <<< "${ANDALUS_CARGO:-}"

files() {
  local f bad=0
  while IFS= read -r -d '' f; do
    bash -n "$f" || bad=1
    # what is shown in a terminal is English only
    if LC_ALL=C.UTF-8 grep -nP '[\x{0600}-\x{06FF}]' "$f"; then echo "$f: Arabic in a terminal script" >&2; bad=1; fi
  done < <(git ls-files -z '*.sh' packaging/arch/PKGBUILD)
  while IFS= read -r -d '' f; do
    python3 -c 'import ast, sys; ast.parse(open(sys.argv[1], encoding="utf-8").read(), sys.argv[1])' "$f" || bad=1
  done < <(git ls-files -z '*.py')
  # nobody's home folder in what is shipped (dotfiles have @HOME@: data/tasks/lib/common.sh, render)
  if git grep -nIE '/home/[a-z]' -- dotfiles data scripts system brave icons packages packaging; then echo "a home path is in the files above" >&2; bad=1; fi
  # one version everywhere
  local v; v=$(sed -n 's/^pkgver=//p' packaging/arch/PKGBUILD)
  for f in apps/*/Cargo.toml crates/*/Cargo.toml; do
    grep -qx "version = \"$v\"" "$f" || { echo "$f: not version $v" >&2; bad=1; }
  done
  # (makepkg refuses to run as root)
  if [ "$(id -u)" != 0 ]; then
    (cd packaging/arch && makepkg --printsrcinfo) | diff packaging/arch/.SRCINFO - || { echo ".SRCINFO is old: makepkg --printsrcinfo > .SRCINFO" >&2; bad=1; }
  fi
  [ "$bad" = 0 ]
  cargo run --locked "${more[@]}" -q -p andalus -- data check
}
# Arch always has the newest Rust, and each one brings new remarks on style: those are shown, and
# only what is likely a mistake stops the check.
lint() { cargo clippy --locked "${more[@]}" --workspace --all-targets -- -D clippy::correctness -D clippy::suspicious -D unused; }
tests() { cargo test --locked "${more[@]}" --workspace --no-fail-fast; }

case ${1:-all} in
  files|lint|tests) "$1" ;;
  all) files; lint; tests ;;
  *) echo "usage: scripts/check.sh [files|lint|tests]" >&2; exit 2 ;;
esac
echo "${1:-all}: OK"

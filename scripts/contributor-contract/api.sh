#!/usr/bin/env bash
# Generate the Rustdoc inventories from the actual locked workspace, so the
# pre-release upstream staging pin is honored without rewriting manifests.
set -euo pipefail
baseline="$(realpath "$1")"
head="$(realpath "$2")"
out="$(realpath -m "$3")"
mkdir -p "$out"/{baseline,current}
toolchain=1.100.0
for spec in cbvault-format:default cbvault-format:no-default cbvault-chess:default cbvault:default; do
  pkg="${spec%:*}"
  mode="${spec#*:}"
  flags=()
  if [[ "$mode" == no-default ]]; then flags+=(--no-default-features); fi
  for arm in baseline current; do
    root="$head"; [[ "$arm" == baseline ]] && root="$baseline"
    (
      cd "$root"
      RUSTC_BOOTSTRAP=1 cargo +"$toolchain" rustdoc --locked --lib -p "$pkg" "${flags[@]}" -- -Z unstable-options --output-format json --document-private-items
      cp "${CARGO_TARGET_DIR:-$root/target}/doc/${pkg//-/_}.json" "$out/$arm/${spec//:/-}.json"
    )
  done
  cargo +"$toolchain" semver-checks check-release --release-type patch \
    --baseline-rustdoc "$out/baseline/${spec//:/-}.json" \
    --current-rustdoc "$out/current/${spec//:/-}.json" \
    2>&1 | tee "$out/${spec//:/-}.log"
done
(
  cd "$out"
  sha256sum baseline/*.json current/*.json > SHA256SUMS
)

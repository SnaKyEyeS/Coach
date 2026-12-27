# The licences of the crates in coach-host: `bash packaging/macos/licenses.sh FILE`, at the
# root of the sources, with cargo and cargo-about, and the crates already there (no network).
# What follows FILE goes to cargo-about: the Linux package says its own target there, and
# --workspace for the command line beside the host (packaging/nix/package.nix).
#
# cargo-about finds which crates and licences there are, and stops at a licence that
# about.toml does not name. Its texts are one of each, often without the authors' names,
# so the files that each crate brings itself follow, whole.
set -euo pipefail
out=$1
shift
extra=("$@")
here=packaging/macos

about() {
  cargo about generate --offline --frozen --fail -c $here/about.toml \
    -m crates/coach-host/Cargo.toml ${extra[@]+"${extra[@]}"} "$@"
}
about $here/licenses.hbs -o "$out"
list=$(mktemp)
about $here/crate-dirs.hbs -o "$list"

printf '\n\n%s\n%s\n' "$(printf '=%.0s' {1..80})" \
  "The crates' own licence and notice files, as they come." >> "$out"
while read -r name version manifest; do
  [ -n "$name" ] || continue
  # -H: a directory of the vendored crates may be a link.
  find -H "$(dirname "$manifest")" -maxdepth 1 -type f \
    \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'copyright*' -o -iname 'notice*' \) |
    LC_ALL=C sort |
    while read -r file; do
      printf '\n---------- %s %s: %s\n\n' "$name" "$version" "$(basename "$file")"
      cat "$file"
    done >> "$out"
done < "$list"
rm "$list"
grep -q '^---------- ' "$out"

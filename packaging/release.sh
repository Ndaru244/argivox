#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
test "$(uname -m)" = x86_64
grep -qx 'ID=fedora' /etc/os-release
grep -qx 'VERSION_ID=45' /etc/os-release
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml)
test -n "$version"
name=argivox-$version
if command -v rustfmt >/dev/null; then cargo fmt --check; fi
cargo check --locked --all-targets
cargo test --locked --all-targets
cargo build --release --locked
desktop-file-validate assets/io.github.Ndaru244.Argivox.desktop
shellcheck packaging/*.sh
mkdir -p dist
stage=$(mktemp -d "$PWD/dist/stage.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$name"
cp "${CARGO_TARGET_DIR:-target}/release/argivox" assets/io.github.Ndaru244.Argivox.desktop assets/io.github.Ndaru244.Argivox.png packaging/install.sh README.md LICENSE "$stage/$name/"
tar -C "$stage" -czf "$stage/$name.tar.gz" "$name"
rpmbuild -bb --define "_tmppath $stage" --define "_topdir $stage" --define "_sourcedir $stage" \
    --define "cargo_version $version" packaging/argivox.spec
rpm_file=$(basename "$stage"/RPMS/x86_64/argivox-*.rpm)
key=240075699BB2079A834A194E8EB68DCA20F44A81
cd "$stage"
mv "RPMS/x86_64/$rpm_file" .
gpg --batch --armor --export "$key" > argivox-public.asc
test -s argivox-public.asc
rpmsign --define "_tmppath $stage" --define "_openpgp_sign gpg" --addsign --key-id "$key" "$rpm_file"
mkdir rpmdb
rpmkeys --dbpath "$stage/rpmdb" --define "_keyring rpmdb" --import argivox-public.asc
rpmkeys --dbpath "$stage/rpmdb" --define "_keyring rpmdb" --define "_pkgverify_level all" --checksig --verbose "$rpm_file"
for file in "$rpm_file" "$name.tar.gz"; do
    sha256sum "$file" > "$file.sha256"
    sha256sum -c "$file.sha256"
done
mv "$rpm_file" "$rpm_file.sha256" "$name.tar.gz" "$name.tar.gz.sha256" argivox-public.asc ../

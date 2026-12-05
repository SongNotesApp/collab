# Packaging and releases

The Linux packages are built from the tagged source with `scripts/dist-linux.sh`, inside an Ubuntu 24.04 container
(`scripts/dist-linux-container.sh`) so the binary needs no newer glibc than 2.39 and runs on current Debian, Ubuntu, Fedora and Arch.
A binary built on a distribution with a newer glibc does not run on an older one.

```sh
export CARGO_TARGET_DIR=/path/to/scratch       # outside the checkout
export NFPM_DIR=/path/to/dir-with-nfpm          # nfpm 2.49.0, verified against its published sha256
scripts/dist-linux-container.sh                 # archives (tar.gz, zip), deb, rpm and Arch packages into dist/
scripts/package-smoke.sh                        # installs each package in a throwaway container and runs it
scripts/sign-dist.sh                            # a detached gpg signature (.sig) for every package and archive
```

Packages: `songnotes-collab` (desktop entry and icons) and `songnotes-collab-standalone` (the binary only), as deb, rpm and Arch `pkg.tar.zst`, plus
`collab-VERSION-x86_64-unknown-linux-gnu.tar.gz` and `.zip` (with a user-level `install.sh`). nfpm configs are in `packaging/nfpm/`.
Every binary is smoke-tested with `--version` in each package. Build paths are remapped, so no build-machine path ends up in the binary.

### The version the app shows

Each app shows its version small in the header (desktop: by the title, with an About tooltip; phone: at the right of the top bar,
tap and hold for About) and prints it with `--version`. A `build.rs` in the app crate stamps it: the Cargo version, then the short commit
hash when the crate is built from its own git checkout (`v1.0.1 · 1a2b3c4`), `-dirty` when tracked files have uncommitted changes, and
`dev` for a debug build. A build without the repository's `.git` (a source tarball, no git installed, or a tarball unpacked inside some
other repository such as a packaging checkout) shows the plain version (`v1.0.1`); set `SONGNOTES_GIT_HASH` to stamp a known commit
anyway. Release builds come from a clean tag checkout, so they show `v1.0.1 · <hash>`; `--version` still starts with the name and the
version, which the package smoke tests read.

## Android

`scripts/dist-android.sh` builds one apk per ABI (arm64-v8a, x86_64) and the aab for Google Play into `dist/`. It signs with the release
key when `SONGNOTES_ANDROID_KEYSTORE`, `SONGNOTES_ANDROID_KEYSTORE_PASSWORD`, `SONGNOTES_ANDROID_KEY_ALIAS` and
`SONGNOTES_ANDROID_KEY_PASSWORD` are set (or `app/android/key.properties` exists; both are git-ignored); otherwise the files are named
`-debug-signed` and only good for local installs. See [android.md](android.md) for the build and the phone check.

## Windows and macOS

Built natively on GitHub-hosted runners by the Release workflow (`.github/workflows/release.yml`, on `v*` tags): `scripts/dist-windows.ps1` (`windows-2022`) makes `collab-VERSION-x86_64-pc-windows-msvc.zip` and the standalone `.exe`; `scripts/dist-macos.sh` (`macos-15`, Apple Silicon only) makes `collab-VERSION-aarch64-apple-darwin.zip`, `.dmg` and `.tar.gz` with an app bundle. Each job runs the binary with `--version` and checks that no runner path is in it. Download the artifacts into `dist/` (`gh run download RUN -D dist/`, then flatten) before `run github`.

Signing: release macOS builds are Developer ID signed (hardened runtime, secure timestamp, entitlements in `scripts/macos-entitlements.plist`) and notarized, with the ticket stapled to the app and the dmg. `scripts/dist-macos.sh` does this through `scripts/macos-sign.sh` when `MACOS_SIGN_IDENTITY` names a Developer ID Application certificate in the keychain; with `NOTARY_PROFILE` set to an `xcrun notarytool store-credentials` profile it also submits the app (zipped) and the dmg, waits, staples and validates. Without `MACOS_SIGN_IDENTITY` the app is ad-hoc signed; without `NOTARY_PROFILE` it is signed but not notarized. Notarization can take an hour or more. The Windows exe is not Authenticode signed yet: that needs a Windows code-signing certificate (`WINDOWS_SIGN_PFX` and `WINDOWS_SIGN_PASSWORD` for `scripts/dist-windows.ps1`). No WiX installer is made (Windows ships a zip and a standalone exe).

## Release

```sh
scripts/weirdnet-release/run --dry-run "Title of the release"   # then without --dry-run
# build, smoke-test and sign dist/ from the tag (above), then:
scripts/weirdnet-release/run github VERSION                     # GitHub release with SHA256SUMS
scripts/weirdnet-release/run assets VERSION                     # every platform file is on the release
scripts/post-release.sh VERSION                                 # Arch recipe and packaging/nix/release.json
scripts/weirdnet-release/run taur VERSION --dry-run             # then without --dry-run
```

The Arch recipe (`packaging/arch/songnotes-collab-bin`) installs the release archive; `flake.nix` and `packaging/nix` do the same for Nix.

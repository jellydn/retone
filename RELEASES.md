# Releases

## Make a release

1. Set `version` in `Cargo.toml` (for example `0.1.0-beta.2`), and run `cargo build` to update `Cargo.lock`.
2. Add a section at the top of [RELEASE_NOTES.md](RELEASE_NOTES.md) that starts with `## Retone <version> — <date>`.
3. If a supported Pi or OpenCode version changed since the last release, run the no-history check on a Mac with that CLI installed, and add the version to `VERIFIED` in `src/provider/pi.rs` or `src/provider/opencode.rs` only when it passes:

   ```bash
   sh scripts/cli-history-check.sh pi ollama/qwen2.5:3b
   sh scripts/cli-history-check.sh opencode ollama/qwen2.5:3b   # or an opencode/…-free model
   ```

   Do not use the CLI elsewhere while it runs. It never deletes the CLI's files.

4. Merge to `main`, then push the tag:

   ```bash
   git tag v0.1.0-beta.2 && git push origin v0.1.0-beta.2
   ```

The [Release workflow](.github/workflows/release.yml) then:

1. runs fmt, clippy and the tests;
2. builds `Retone.app` with `scripts/release.sh` and makes `Retone-<version>.dmg`, `Retone-<version>.zip` and `SHA256SUMS`;
3. publishes the GitHub release. A tag with `-` (such as `-beta.1`) is a **pre-release** and is not marked latest;
4. commits the new `Casks/retone.rb` (and `appcast.xml` when Sparkle is set up) to `main`. A pre-release skips this step, so Homebrew and Sparkle stay on the latest stable release.

The tag must match the `Cargo.toml` version, or the build stops.

## Build the assets locally

```bash
sh scripts/release.sh        # target/release/assets
```

## Signing

Releases are **ad-hoc signed** unless a stable certificate is available. With ad hoc signing, macOS asks for the Accessibility grant again after each update.

`scripts/bundle.sh --release` uses a codesigning identity named **Retone Release Signing** when the keychain has one, or `SIGNING_IDENTITY` when set. A stable self-signed certificate keeps the Accessibility grant across updates. CI does not import a certificate yet.

## Sparkle (automatic updates)

Sparkle is optional. Without the private key the release has no automatic updates, because Sparkle must never install an update it cannot verify. Homebrew installs never use Sparkle.

Retone has its own EdDSA key pair. Updates are signed with it, not notarized by Apple.

- **Public key**: `SPARKLE_PUBLIC_KEY` in [release.yml](.github/workflows/release.yml). The bundle writes it to `Info.plist` as `SUPublicEDKey`, with `SUFeedURL` = `https://jellydn.github.io/retone/appcast.xml`.
- **Private key**: in the maintainer's login keychain (account `retone`) and in `~/.config/retone/sparkle/retone-sparkle-private.key` (mode `600`) on the Mac that made it. Never commit it. Keep an offline backup, for example in a password manager: if it is lost, installed copies cannot verify new updates.

To turn Sparkle on for releases, add the private key as a repository secret (once):

```bash
gh secret set SPARKLE_PRIVATE_KEY < ~/.config/retone/sparkle/retone-sparkle-private.key
```

The next stable release then embeds Sparkle, signs the DMG with `sign_update` (`sparkle:edSignature` and `length`), and commits `docs/appcast.xml` to `main`. GitHub Pages publishes it from `docs/`. A pre-release does not change the feed.

To make a new key pair (only when the old one is lost or leaked; installed copies then need one manual update):

`generate_keys` reuses the key already stored for an account, so use a new account name (here `retone-2`):

```bash
tools=$(sh scripts/sparkle-tools.sh)
"$tools/bin/generate_keys" --account retone-2      # prints the new public key
"$tools/bin/generate_keys" --account retone-2 -x ~/.config/retone/sparkle/retone-sparkle-private-2.key
```

`generate_keys -x` does not overwrite a file, so the new key gets a new file name. Check that the public key differs from the one in `release.yml`, then set the new public key there and the new secret from `retone-sparkle-private-2.key`. After a leak, delete the old keychain item (Keychain Access, account `retone`).

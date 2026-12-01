# 0005. Distribution, signing and updates

Date: 2026-11-21

## Status

Accepted

## Context

There is no Apple Developer ID. The app needs Accessibility, which macOS ties to the code signature. Users install from GitHub Releases or a Homebrew cask in this repo.

## Decision

- Releases are ad-hoc signed, or signed with a stable self-signed "Retone Release Signing" certificate when available, which keeps the Accessibility grant across updates.
- Assets: DMG, ZIP and `SHA256SUMS` from `scripts/release.sh`; tags with `-` publish as GitHub pre-releases.
- Sparkle 2 is loaded at run time from the bundle, and only when the bundle has `SUPublicEDKey`. Without a key the release ships without Sparkle, never with unverified updates.
- Exactly one update owner: when Homebrew installed Retone, Sparkle does not start and Settings points to `brew upgrade`.
- The release workflow writes `Casks/retone.rb` (and `docs/appcast.xml` with a key) to `main` after publishing. GitHub Pages serves `docs/` from `main`, so the feed is `https://jellydn.github.io/retone/appcast.xml` (`SUFeedURL`).
- Retone has its own EdDSA key pair (Sparkle `generate_keys --account retone`). The public key is in the release workflow, because it is not secret and a fixed value cannot drift. The private key stays off the repository; CI gets it only as the `SPARKLE_PRIVATE_KEY` secret.
- Updates are signed with that EdDSA key, not notarized by Apple. Sparkle accepts an update from an ad-hoc signed app because the EdDSA signature is valid, even though the code signature changes with each build.

## Consequences

- Without the certificate, users must grant Accessibility again after each update, also after a Sparkle update.
- Sparkle needs the `SPARKLE_PRIVATE_KEY` secret (see RELEASES.md). If the private key is lost, installed copies cannot verify new updates and users must download one release by hand.

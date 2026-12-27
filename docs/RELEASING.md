# Releasing

Releases are built by [cargo-dist](https://axodotdev.github.io/cargo-dist/) from
`dist-workspace.toml`. Pushing a `vX.Y.Z` tag runs `.github/workflows/release.yml`, which builds
macOS and Linux binaries (arm64 and x86_64), creates a GitHub release, and publishes the npm package
`driftwall` (a thin installer that downloads the matching binary).

## Prerequisites, once

1. The repository must be public. The npm package downloads binaries from the GitHub release, and a
   private repository's release assets are not downloadable by npm users.
2. npm publishes through trusted publishing (GitHub's OIDC id-token); no npm token exists anywhere.
   On npmjs.com, add a trusted publisher for the package `driftwall`: GitHub Actions, repository
   `phanshiyu/driftwall`, workflow filename `release.yml` (the workflow the tag starts; it calls
   `publish-npm.yml`). If npm rejects a publish, the setting may need `publish-npm.yml` instead. A
   trusted publisher can only be added to a package that exists, so 0.1.0 was published by hand
   (`npm publish driftwall-npm-package.tar.gz --access public` with the tarball from the release);
   every later version goes through CI.

## Each release

1. Update `CHANGELOG.md`, set `version` in `Cargo.toml`, and let `scripts/gate.sh` pass.
2. Preview: `dist plan` lists every artifact the tag would produce.
3. Commit, then `git tag vX.Y.Z && git push origin main vX.Y.Z`.

Windows is not a release target yet: path handling has only been exercised on Unix.
`.github/workflows/release.yml` is generated. Change `dist-workspace.toml` and run `dist generate`.
One line is then fixed by hand: dist 0.34 renders the local publish job as
`uses: $/.github/workflows/publish-npm.yml`; change `$/` to `./`. `tests/release.rs` fails until
you do, and `allow-dirty = ["ci"]` lets dist accept the edit.

Every action is pinned to a commit. dist reads the ones in `release.yml` from
`[dist.github-action-commits]` in `dist-workspace.toml`, but leaves out the version comment (`# v6`)
that Renovate reads. Put the comments back by hand; `tests/release.rs` fails until you do.

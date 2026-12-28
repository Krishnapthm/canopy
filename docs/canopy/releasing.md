# Releasing

Maintainers only. Moved from the README.

1. Set `version` in Cargo.toml, merge to main and wait for ci on main to pass.
2. In the same change, add `## [<version>] - yyyy-mm-dd` to CHANGELOG.md (AGENTS.md, "Changelog").
   It becomes the docs page and the GitHub release notes.
3. Run `just pre-release` and review what it prints. It fails without that entry.
4. `git tag v<version> && git push origin v<version>`.

The release workflow first checks the changelog entry, then builds every platform, waits for that ci run, and publishes a GitHub
Release with the archives, `SHA256SUMS` and both installers. Actions > release > Run workflow
builds everything without publishing.

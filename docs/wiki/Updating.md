# Updating

Canopy tells you when a newer release exists and can install it for you. It never installs anything on its own: you press **Update now** or run `canopy update`.

## The update notice

When you open Canopy, it asks github.com once for the newest release. If that is newer than yours, a toast appears:

> **Canopy 0.1.12 is available**
> You have 0.1.11. Update now installs it, then relaunch Canopy to use it.

Click the toast to unfold it. **Update now** installs the release in the background and a second toast tells you when it is done. Close the toast to leave it for later. Canopy asks again the next time it opens, and not before.

If this copy cannot update itself, the toast says why and its button is **View release**, which opens the release page in your browser. That happens for a source build, a copy from a package manager, and a system with no release build (Windows, Intel Macs).

To check by hand, open **Help > Check for Updates**. It answers whether or not an update exists, and works even when the start-up check is off.

## From a terminal

```sh
canopy update --check   # prints "canopy 0.1.12 is available (you have 0.1.11)" or "canopy 0.1.11 is up to date"
canopy update           # installs the newest release
```

`canopy update` runs the same installer as the [README](https://github.com/Krishnapthm/canopy#install), so running the install command again does the same thing. Both say "already up to date" and change nothing when you have the newest release. After an update, quit Canopy and open it again: the window you have open keeps running the old version. Terminals and agents keep running in [herdr-core](herdr-core) while you do.

## Turn the start-up check off

```toml
[updates]
check = false
```

With `check = false` Canopy makes no request at all unless you ask with Check for Updates or `canopy update`. See [Config Reference](Config-Reference#updates).

## What is sent

The start-up check is one `curl -I` request to `https://github.com/Krishnapthm/canopy/releases/latest`. GitHub answers with a redirect to the newest release's page, and Canopy reads the version from it. There is no account, no token and no identifier, and Canopy does not repeat the request while it runs. A failed check at start-up is not an error you did anything to cause, so it stays quiet; one you asked for shows a toast. See [Security and Privacy](Security-and-Privacy#network-and-telemetry).

## How it works

`canopy update` downloads the release's `install.sh`, checks the download, and runs it. The script downloads the archive for your system, verifies its SHA-256 checksum against the release's `SHA256SUMS`, and replaces the app: `~/Applications/Canopy.app` on macOS, `~/.local/share/canopy` on Linux. It does not touch your settings, spaces or herdr-core.

A copy updates itself only when it runs from one of those two places and without its own `CANOPY_HOME`. Anything else, such as `scripts/dev` or a build in `target/`, is left alone.

macOS builds are ad hoc signed, so macOS may ask again for permissions the new copy had. The installer keeps a Developer ID signature when a release has one.

The installer never upgrades herdr-core. Run `hc update` for that, see [herdr-core](herdr-core#install-and-update-the-core).

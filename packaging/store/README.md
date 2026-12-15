# LeetDesk Microsoft Store x64 preparation

The MSIX channel is separate from the GitHub portable ZIP. Packaged Windows
launches use the app's own `%LOCALAPPDATA%\Packages\<package family name>\LocalState`
when not overridden; portable launches retain their current `data/` behavior.
The packaged app opens the Microsoft Store for updates instead of replacing its
installed executable. The EXE remains a full-trust Windows desktop app so it can
run user-initiated Go and Java tools as the current user. It does not need elevation.

## Build the Store-identity package

Reserve the app name in Partner Center and copy the three values from
**Product identity**: `Package/Identity/Name`, `Package/Identity/Publisher`,
and `Package/Properties/PublisherDisplayName`. Use these values verbatim.
A test package is not a Store submission. Do not upload CI test identities or certificates.

On Windows (x64 Rust stable, Windows SDK and Python 3.11+):

```powershell
cargo build --locked --release --bin leetdesk
python scripts/package-store-msix.py --identity-name '<Package/Identity/Name>' --publisher '<Package/Identity/Publisher>' --publisher-display-name '<PublisherDisplayName>' --package-version 1.0.0.0 --exe target/release/leetdesk.exe --stage msix-stage
# Run from a Developer PowerShell with the Windows SDK on PATH.
makeappx pack /d msix-stage /p LeetDesk-Store-x64.msix
```

MSIX package version is separate from the application version (currently 0.3.1). Use a monotonically increasing Store package version with a nonzero major and fourth field set to zero.

The checked-in CI workflow builds, packs, unpacks, and installs a disposable
test-identity copy. It never submits to Partner Center, and only uploads the
unsigned test package as a CI artifact. The Store will sign the actual Store
package after certification.

## Before submission

- On a clean, supported Windows test machine, launch from Start without a
  developer environment and open the offline course library. Save a note
  and a draft, relaunch, and verify they persist. Upgrade a separately signed
  test package with the same identity and verify both persist.
- Validate optional WebView2 login and the missing-Go/JDK experience separately.
  The package doesn't bundle language toolchains or modify the Windows policy.
- Back up portable `data/` while LeetDesk is closed. The Store build does not
  import, overwrite, or delete it. Use LeetDesk's notes export/import for
  supported content rather than copying login data. Verify migrations with
  non-sensitive sample notes before recommending them. Export important data
  before uninstalling; Windows can remove the package's LocalState.
- Review the privacy policy, permissions explanation, screenshots and
  certification notes before any submission. Document that local code execution
  is not a sandbox. Verify the current integration and content distribution
  permissions before listing online LeetCode functionality.

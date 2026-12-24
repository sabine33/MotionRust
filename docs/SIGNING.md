# Release signing guide

MotionRust's release workflow can **code-sign and notarize** release artifacts
automatically when signing secrets are present in the repository. Without those
secrets it still builds and publishes unsigned binaries.

| OS | Format | Signing needed to avoid OS warnings? | Cost |
| :-- | :-- | :-- | :-- |
| **macOS** | `.dmg` | **Yes** — Apple **Developer ID** signature **+ notarization + stapling** | Apple Developer Program, $99/year |
| **Windows** | `.zip` | **Yes** (Authenticode); SmartScreen reputation still varies by cert type | OV code-signing cert (~$200+/year), EV cert, or Azure Trusted Signing |
| **Linux** | `.tar.gz` | No Gatekeeper-style block; GPG-signed checksums recommended | Free |

Signing is wired into `.github/workflows/release.yml`. Add the secrets below
under **Repository → Settings → Secrets and variables → Actions**, and the next
release will be signed automatically. Until then, the signing steps print a
message and skip cleanly.

---

## 1. macOS — Developer ID + notarization (required for clean downloads)

Downloaded apps/binaries are quarantined by Gatekeeper. To open with **no
"unidentified developer" / "cannot verify" warning**, a binary must be:

1. Signed with a **Developer ID Application** certificate (`codesign`,
   hardened runtime), and
2. **Notarized** by Apple (`notarytool`) and the ticket **stapled** to the
   `.dmg`.

Ad-hoc signatures (`codesign -s -`) or self-signed certs are **not enough**.

### What you need

- An active [Apple Developer Program](https://developer.apple.com/programs/)
  membership ($99/year).
- In [Certificates, Identifiers & Profiles](https://developer.apple.com/account/resources/certificates/list),
  create a **Developer ID Application** certificate and export it from
  Keychain Access as `cert.p12` with a password.
- An Apple ID **app-specific password** from <https://account.apple.com>
  (Sign-In and Security → App-Specific Passwords) for notarization.
- Your **Team ID** from <https://developer.apple.com/account> → Membership details.

### Add these GitHub secrets

```bash
# macOS certificate (.p12) as base64
base64 -i cert.p12 | tr -d '\n' | pbcopy   # macOS
# Linux: base64 -w0 cert.p12
```

| Secret | Value |
| :-- | :-- |
| `MACOS_CERT_P12_BASE64` | base64 of the exported Developer ID Application `.p12` |
| `MACOS_CERT_PASSWORD` | password you set when exporting the `.p12` |
| `MACOS_NOTARY_APPLE_ID` | Apple ID email used for notarization |
| `MACOS_NOTARY_TEAM_ID` | 10-character Apple Developer Team ID |
| `MACOS_NOTARY_APP_PASSWORD` | Apple ID app-specific password |

### What CI does when these exist

- Imports the `.p12` into a temporary keychain.
- Signs `target/release/motionrust` with `codesign --force --options runtime --timestamp`.
- Verifies the signature with `codesign --verify --strict`.
- Builds the `.dmg` (with `install.sh`, `README.md`, `LICENSE`, `CHANGELOG.md`).
- Runs `xcrun notarytool submit --wait`, then `xcrun stapler staple` and
  `stapler validate` on the `.dmg`.

Users can verify the result locally:

```bash
codesign --verify --strict --verbose=2 motionrust
spctl --assess --type execute --verbose=4 motionrust
spctl --assess --type open --context context:primary-signature --verbose=4 motionrust-macos-*.dmg
```

> If you are not ready to pay for an Apple Developer account, users can still
> run the unsigned binary by right-clicking → **Open**, or:
> `xattr -d com.apple.quarantine motionrust`. Building from source with
> `cargo install --path .` also avoids the quarantine flag.

---

## 2. Windows — Authenticode signing

Unsigned downloads trigger **"Windows protected your PC"** (SmartScreen).
Signing the `.exe` with an Authenticode certificate removes the "Unknown
publisher" label; reputation is best with an **EV certificate** or
**Azure Trusted Signing**. An OV certificate works but SmartScreen reputation
can take time to build.

### What you need

- A Windows code-signing certificate (`.pfx`/`.p12`) from a CA such as DigiCert,
  Sectigo, or SSL.com. Export it with its password.
- On the runner, CI uses `signtool.exe` from the preinstalled Windows SDK and
  DigiCert's RFC 3161 timestamp server (`http://timestamp.digicert.com`).

### Add these GitHub secrets

PowerShell:

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes("cert.pfx")) | Set-Clipboard
```

| Secret | Value |
| :-- | :-- |
| `WINDOWS_CERT_PFX_BASE64` | base64 of the code-signing `.pfx` |
| `WINDOWS_CERT_PASSWORD` | password for the `.pfx` |

### What CI does when these exist

- Decodes the `.pfx` to a temporary file.
- Runs `signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256`.
- Verifies with `signtool verify /pa`.
- Packages the signed `motionrust.exe` into the release `.zip`.

### Azure Trusted Signing alternative

If you prefer [Azure Trusted Signing](https://azure.microsoft.com/products/trusted-signing)
(no long-lived `.pfx` to manage), it can replace the `signtool` step using
`azure/trusted-signing-action` with an Azure service principal. Open an issue
or PR if you want that variant wired in — the rest of the pipeline stays the
same.

---

## 3. Linux — GPG signing (optional)

Linux does not gatekeep downloaded binaries like macOS/Windows, but signing
`SHA256SUMS.txt` lets users verify authenticity with GPG.

### Add these GitHub secrets

```bash
gpg --armor --export-secret-keys YOUR_KEY_ID | base64 -w0   # GPG_PRIVATE_KEY_BASE64
gpg --armor --export YOUR_KEY_ID | base64 -w0               # GPG_PUBLIC_KEY_BASE64 (optional)
```

| Secret | Value |
| :-- | :-- |
| `GPG_PRIVATE_KEY_BASE64` | base64 of your ASCII-armored private key |
| `GPG_PASSPHRASE` | key passphrase (empty if none) |
| `GPG_PUBLIC_KEY_BASE64` | optional — published next to the release as `motionrust-release-key.asc` |

### What CI does when these exist

- Imports the private key in the publish job.
- Creates `SHA256SUMS.txt.asc` (detached armored signature).
- Verifies the signature.
- Attaches `SHA256SUMS.txt.asc` (and optionally the public key) to the GitHub Release.

Users verify with:

```bash
gpg --import motionrust-release-key.asc
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt
```

---

## Current status

Until the secrets above are configured, releases are **unsigned**:

- macOS: Gatekeeper will warn on downloaded `.dmg` binaries (right-click → Open
  or `xattr -d com.apple.quarantine`).
- Windows: SmartScreen may show "Windows protected your PC" (More info → Run anyway).
- Linux: no OS warning; verify `SHA256SUMS.txt`.

Once secrets are added, no workflow changes are needed — the next automatic
release will be signed/notarized per OS.

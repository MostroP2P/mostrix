## Verifying the Release
In order to verify the release, you'll need to have gpg or gpg2 installed on your system. Once you've obtained a copy (and hopefully verified that as well), you'll first need to import the keys that have signed this release if you haven't done so already:
```bash
curl https://raw.githubusercontent.com/MostroP2P/mostrix/main/keys/negrunch.asc | gpg --import
curl https://raw.githubusercontent.com/MostroP2P/mostrix/main/keys/arkanoider.asc | gpg --import
```
Once you have the required PGP keys, you can verify the release (assuming manifest.txt.sig.negrunch, manifest.txt.sig.arkanoider and manifest.txt are in the current directory) with:
```bash
gpg --verify manifest.txt.sig.negrunch manifest.txt
gpg --verify manifest.txt.sig.arkanoider manifest.txt

gpg: Signature made fri 10 oct 2025 11:28:03 -03
gpg:                using RSA key 1E41631D137BA2ADE55344F73852B843679AD6F0
gpg: Good signature from "Francisco Calderón <fjcalderon@gmail.com>" [ultimate]

gpg: Signature made fri 10 oct 2025 11:28:03 -03
gpg:                using RSA key 2E986CA1C5E7EA1635CD059C4989CC7415A43AEC
gpg: Good signature from "Arkanoider <github.913zc@simplelogin.com>" [ultimate]

```
That will verify the signature of the manifest file, which ensures integrity and authenticity of the archive you've downloaded locally containing the binaries. Next, depending on your operating system, you should then re-compute the sha256 hash of the archive with `shasum -a 256 <filename>`, compare it with the corresponding one in the manifest file, and ensure they match exactly.


## What's Changed in 0.3.9

### 🚀 Features


* Windows desktop notifications via toast by [@arkanoider](https://github.com/arkanoider)
* Desktop Popups toggle in the Settings tab by [@arkanoider](https://github.com/arkanoider)
* desktop notifications with Mostrix icon by [@arkanoider](https://github.com/arkanoider)
* support pending-settle bond state by [@arkanoider](https://github.com/arkanoider)
* Background Alerts submenu with sound, desktop and preview switches by [@arkanoider](https://github.com/arkanoider)
* desktop notifications with Mostrix icon by [@arkanoider](https://github.com/arkanoider)
* typed out-of-focus alerts with per-priority sounds by [@arkanoider](https://github.com/arkanoider)
* check the escrow before resolving a dispute by [@arkanoider](https://github.com/arkanoider)
* show the real order state of a dispute by [@arkanoider](https://github.com/arkanoider)
* add admin-order-info request by [@arkanoider](https://github.com/arkanoider)

### 🐛 Bug Fixes


* complete bidi filter and escape Linux notification body by [@arkanoider](https://github.com/arkanoider)
* drop U+FFFE / U+FFFF from Windows toast text by [@arkanoider](https://github.com/arkanoider)
* address ermeme review on #231 by [@arkanoider](https://github.com/arkanoider)
* review nits on the alerts submenu by [@arkanoider](https://github.com/arkanoider)
* address CodeRabbit review on #229 by [@arkanoider](https://github.com/arkanoider)
* distinct silent kitty toasts and privacy-safe desktop default by [@arkanoider](https://github.com/arkanoider)
* role-aware urgent sound for trade DMs by [@arkanoider](https://github.com/arkanoider)
* clarify pending-settle bond warning by [@arkanoider](https://github.com/arkanoider)
* flag in-flight payouts on admin terminal statuses by [@arkanoider](https://github.com/arkanoider)
* drop Shift+U on Disputes Pending by [@arkanoider](https://github.com/arkanoider)
* close the remaining false-green Mostro checks by [@arkanoider](https://github.com/arkanoider)
* never show a green Mostro check for unverified states by [@arkanoider](https://github.com/arkanoider)

### 💼 Other


* feat(alerts): Background Alerts submenu with sound, desktop and preview switches by [@arkanoider](https://github.com/arkanoider) in [#231](https://github.com/MostroP2P/mostrix/pull/231)
* Merge origin/main into feat/notification-settings by [@arkanoider](https://github.com/arkanoider)
* feat(alerts): desktop notifications with Mostrix icon by [@arkanoider](https://github.com/arkanoider) in [#229](https://github.com/MostroP2P/mostrix/pull/229)
* feat(alerts): typed out-of-focus alerts with per-priority sounds by [@arkanoider](https://github.com/arkanoider) in [#228](https://github.com/MostroP2P/mostrix/pull/228)
* feat: support pending-settle bond state by [@arkanoider](https://github.com/arkanoider) in [#227](https://github.com/MostroP2P/mostrix/pull/227)
* feat(admin): support admin-order-info (real order state) by [@arkanoider](https://github.com/arkanoider) in [#226](https://github.com/MostroP2P/mostrix/pull/226)
* chore(deps): bump rustls to 0.23.46 by [@arkanoider](https://github.com/arkanoider) in [#225](https://github.com/MostroP2P/mostrix/pull/225)

### 📚 Documentation


* drop references to the gitignored .cursor rules by [@arkanoider](https://github.com/arkanoider)
* document admin-order-info and the sqlx 0.9 SQL rules by [@arkanoider](https://github.com/arkanoider)

## Contributors
* [@arkanoider](https://github.com/arkanoider) made their contribution in [#231](https://github.com/MostroP2P/mostrix/pull/231)

**Full Changelog**: https://github.com/MostroP2P/mostrix/compare/v0.3.8...0.3.9

<!-- generated by git-cliff -->

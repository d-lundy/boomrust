# Making a release

1. Set the new version in `Cargo.toml` and `packaging/Info.plist` (`CFBundleShortVersionString`), and raise `CFBundleVersion` by one. Run `cargo check`, which also updates `Cargo.lock`. Commit and push.
2. Wait until [CI](https://github.com/d-lundy/boomrust/actions/workflows/ci.yml) has passed on this commit. It tests every system. Most merges start no run on `main`. If this commit has none, start one: `gh workflow run ci.yml --ref main`.

3. Do the checks that need a person: [hands-on-check.md](hands-on-check.md), and memory and speed as in [measurements.md](measurements.md).
4. Tag the tested commit, with the version from step 1:

   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   ```

5. GitHub builds all five downloads and puts them in a **draft** release, with their SHA-256 and a signed `update.txt`, which tells installed copies about the new version. This runs no tests. It stops if the tag and the versions differ, a download is too big, the Linux program needs a newer glibc than 2.39, or the Mac app is not signed with boomrust's certificate.
6. Open the draft on GitHub, add what is new, try the downloads, and publish it. From then on, installed copies offer it. They only see the release that GitHub calls the latest, so don't mark it as a pre-release.

The workflow never changes a release that is already there. To build a draft again, delete the draft first, then run the failed job again.

To try only the builds, run `gh workflow run Release --ref main`. The files are at the bottom of the run's page for 3 days. In a public repository, anyone with a GitHub account can download them. Without the certificate, the Mac app of such a trial is signed ad hoc and must not be shared.

## The key for updates

This is needed once, before the first release. Installed copies believe only this key. If it gets lost, they can't update themselves any more, and everybody has to install the next version by hand.

1. Install the program that makes it, with `brew install minisign`.
2. Make the key. This also sends it to GitHub as the secret `BOOMRUST_UPDATE_KEY`:

   ```sh
   scripts/update-key.sh
   ```

3. Keep the file `boomrust-update.key` from your home folder in your password manager, then delete it.
4. Commit `packaging/update.pub`. It is not secret.
5. Check it with `gh workflow run Release --ref main`. The job "sign" must not warn that there is no key. A trial signs only a test line, never an `update.txt`.

Until then, boomrust hides everything about updates, and a version tag stops with an error.

## The Mac certificate on GitHub

This is needed once, and again if the certificate changes. The [decisions](decisions.md#signing) say why there is a certificate. Anyone who can push to this repository can use these secrets, so be careful whom you invite.

1. Open **Keychain Access**. Choose **login** on the left and **My Certificates** at the top.
2. Click the row **boomrust**, and only that one. Other certificates must not get into the file.
3. Choose **File > Export Items…**, the format **Personal Information Exchange (.p12)**, and save it as `boomrust.p12` on the Desktop.
4. Type a new, strong password for the file. macOS may then ask for the password of your Mac.
5. Send the file to GitHub:

   ```sh
   base64 -i ~/Desktop/boomrust.p12 | gh secret set MACOS_CERTIFICATE --repo d-lundy/boomrust
   ```

6. Send its password. The command asks for it and does not show it:

   ```sh
   gh secret set MACOS_CERTIFICATE_PASSWORD --repo d-lundy/boomrust
   ```

7. Delete the file:

   ```sh
   rm ~/Desktop/boomrust.p12
   ```

8. Check it with `gh workflow run Release --ref main`. The macOS job must show `signature: certificate boomrust`, and its next step fails if it is a different certificate.

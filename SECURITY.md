# Security policy

Report suspected vulnerabilities privately to the maintainer using GitHub private
vulnerability reporting if enabled. If unavailable, open an issue requesting a
private contact channel without including exploit details.

The app intentionally polls input state and uses Win32 SendInput to continue
combos only in an active Witcher window after a manual attack. It does not need
administrator privileges, install a driver, inject DLLs, patch game memory,
make network requests or transmit recordings. Use the same normal privilege
level for the game and utility. Do not disable antivirus protection.

Download only from this repository's releases. Compare the SHA-256 hash and
inspect BUILD-INFO.txt for the source commit and run. If an attestation was
created successfully, verify it using GitHub CLI:

    gh attestation verify Witcher1ComboAssist.exe --repo AdrianMoroz/witcher1-combo-assist --source-ref refs/heads/main --signer-workflow AdrianMoroz/witcher1-combo-assist/.github/workflows/build.yml

For precise verification, also pass `--source-digest` with the full commit SHA
recorded in BUILD-INFO.txt. The dedicated `ci/provenance-test` branch may
produce test attestations but cannot publish releases. Releases require a
verified attestation for the main-branch source commit.

An attestation is not Authenticode signing or a guarantee of safety. If your
antivirus blocks the executable, wait for the vendor's verdict or submit a
false-positive report yourself if warranted.

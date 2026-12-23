# Alpha.2 security review (2026-12-23)

Scope: source and release workflow of alpha.1, with targeted corrections.
This is a manual review, not penetration testing or formal verification.

| Finding | Assessment and action |
| --- | --- |
| Lockfile regenerated at build time | Supply-chain drift. Recovered exact alpha.1 release lockfile (SHA256 19ee41c1e2646851dfbce823b7bd632fe5ed079fe6d5ba243f1bc93b2e816055), updated only the root package version, and committed it. |
| Mutable Actions tags and stored checkout credentials | Pin action commits, disable checkout credential persistence, keep PR jobs read-only and publishing restricted to main pushes. |
| No automated advisory check | Add versioned cargo-audit and scheduled checks, Dependabot for Cargo and Actions. Advisory scans cannot detect unknown vulnerabilities. |
| DIB slice lifetime covers native write | End mutable slice before DrawIconEx; create a read slice only after GdiFlush. Delete DC before bitmap in teardown to avoid leaving bitmap selected if restoration fails. |
| Window reuse | Include PID in target equality and chain identity; recheck window PID after querying image path. Add regression coverage. |
| Some non-primary mouse controls not canceled | Include middle and extra buttons in cancel checks; fail closed in live mode when Windows mouse buttons are swapped. |
| Polling key states outside the game | Avoid polling alphanumeric/cancel/mouse keys when outside target. Toggle/stop hotkeys still intentionally polled while session active. |
| Reentrant main-window close and error paths | Ignore nested close while a modal callback holds the App borrow. Drop session on timer/loop failure and destroy window on loop error. |
| Missing release identity and provenance | Windows VERSIONINFO, matching release name and file hash, build context, optional GitHub attestation. Not code signing. |

Reviewed: no networking, persistence beyond settings and fingerprint JSON,
privilege escalation, remote process memory access or DLL injection in
application source. Settings/profile loading limits bytes and validates data;
calibration memory and click counts bounded. No embedded game assets or raw
recording output. Win32 handles are owned on the main thread; mutex and process
handles are closed, overlay window deleted before its font, and cursor capture
owns its private bitmap. Partial SendInput insertion attempts a release; Windows
can still reject the release, and focus/physical input can change after the last
guard. No guarantee that the OS delivered a click to gameplay.

Residual limitations: basename matching is not cryptographic authentication;
GetAsyncKeyState may miss short transitions or return zero on failure; no
privileged hooks or injection are added to resolve these limitations. Windows
resources, UI, alternate mouse layouts, high DPI and real combat require
hands-on retesting. Local settings use the current user's LOCALAPPDATA and are
not a security boundary against other software running as that user. The
executable is unsigned; antivirus verdicts are independent. The RustSec
database and GitHub runner images evolve, so locked crate dependencies alone
do not establish reproducibility. No binary was sent to a scanner.

# Witcher 1 Combo Assist — Rust edition

Experimental native Windows accessibility utility for **The Witcher: Enhanced Edition**.
The assistant recognizes the flaming sword cursor and clicks at the combo cue.
You still select enemies, initiate attacks, move and use signs normally. No
game files, memory, difficulty settings or damage values are modified.

This is the separate Rust port of the
[Python reference edition](https://github.com/AdrianMoroz/witcher1-combo-assist-python).
The original Python implementation remains available and was tested by its creator
in actual gameplay. A Windows test build with the upgraded Rust dependencies
was also tested by the creator: live combos, F8 and F12 worked. The optional
windowed indicator and the final published executable still need retesting.

## Download and use

1. Open [Releases](https://github.com/AdrianMoroz/witcher1-combo-assist/releases).
   Download the latest Windows x64 preview executable, **Witcher1ComboAssist.exe**,
   if available. The preview is unsigned. Verify its checksum against
   `SHA256SUMS.txt` if desired; inspect source and build it yourself if preferred.
2. Double-click the executable. No Python, Rust, installer or terminal is
   needed for the prebuilt Windows application.
3. Choose **Start dry run** (does not generate clicks). Focus the game,
   move the pointer inside it, press **F8** to enable, and click an enemy once.
4. Look for "Would click" in Activity when a flaming cursor appears.
   F12 stops the session. Repeat with other enemies and combat styles.
5. If timing is correct, choose **Start live mode**, confirm, switch to
   the game, then press F8. Continue choosing and clicking enemies normally.
6. Press F8 again to turn assistance off. F12 stops the session, and closing
   the window also disables assistance.

The program starts OFF in every session, and enabling it requires a foreground
`witcher.exe` window with the pointer inside the game client. While ON, it stays
enabled across enemies. Focus loss, movement, other controls and inactivity end
the current chain. Returning to the game requires a fresh manual click. Live mode refuses swapped primary mouse buttons rather than guessing input
semantics. The program cannot recognize actual enemies or menu states: turn it off before
opening inventory, dialogue or menus. Do not run multiple copies or the Python
version at the same time. The shared session mutex also rejects overlapping
sessions with Python v0.6+.

### Accessibility and settings

- Remappable F1–F12 toggle and stop keys; default F8 and F12.
- Movement tolerance defaults to 200 screen pixels.
- Optional toggle sounds, textual status and a click-through in-game indicator.
- Native Windows controls; use Tab/Shift+Tab and Space/Enter to navigate buttons.
- The indicator has two sizes and four corners. Exclusive fullscreen may hide
  it (same limitation as Python). Windowed mode is recommended.
- A visual calibration step is unnecessary when the built-in profile works.
  Screen reader compatibility and high-DPI/multi-monitor layout are not yet
  validated. Some very small screens may not fit the fixed-size first-preview panel.

## Built-in and optional custom calibration

The executable embeds the Python project's exact SHA-256 fingerprints of one
known flame image and two ordinary cursor images. No game graphics are included.
The capture format is preserved: 80×80, top-down RGB, grey background 96,
full alpha in the private BGRA DIB, DrawIconEx offset 4 and animation frame 0.
Unknown images never match. Cursor styles or Windows rendering settings may
require recalibration. The Python hash-only JSON format is compatible; the
Python custom NPZ format is not read directly.

1. Choose **Record samples**, switch to the game, press **F6** and fight normally
   for six seconds. F7 stops the recorder. Repeat if needed.
2. Return to the panel. Inspect the enlarged native cursor image. Navigate
   through frames or recording clips using the buttons; label 3+ flame frames
   and 5+ ordinary frames. Do not label blank/invalid frames as flames.
3. Choose **Save profile**, then verify a fresh fight in dry run.
4. The built-in profile checkbox bypasses any custom local profile.

Unlike Python, the Rust preview deliberately captures *only* the independently
rendered Win32 cursor, not the surrounding desktop. Raw calibration samples
stay in memory until cleared or the app is closed, up to 3,600 frames. Saved
custom profiles are JSON fingerprints, not screenshots. This is a privacy
improvement but means you cannot reopen old recordings after exiting. No
automatic migration of Python's preferences or NPZ archive is provided.

Local settings and the optional custom profile are saved under
`%LOCALAPPDATA%\Witcher1ComboAssist\Rust\`. No telemetry or remote service is
used. Activity messages are held only in the control panel (copy with Ctrl+C).
Remove the executable and this local directory to uninstall.
See the [Privacy policy](PRIVACY.md) for details on local processing, retention and deletion.

## Developer setup

On Windows, install stable Rust using [rustup](https://rustup.rs/) and the
Visual Studio C++ Build Tools with Windows SDK. Then:

```powershell
cargo test --all-targets --locked
# From PowerShell with a Windows SDK installed:
./packaging/build-windows.ps1
```

The prebuilt binary uses the Windows GUI subsystem and static MSVC C runtime.
The executable still uses standard Windows system DLLs. GitHub Actions runs
portable tests on Linux and Windows, compiles the release executable, and
publishes a new version on a passing push to main only when its tag does not
already exist. The committed Cargo.lock pins dependency resolution; CI uses
--locked, a fixed Rust toolchain, commit-pinned actions, and a RustSec audit.
The executable includes Windows version metadata, and the release includes
SHA256SUMS.txt and BUILD-INFO.txt. Publication requires verified GitHub build
attestation. See SECURITY.md.
These measures improve provenance but do not imply bit-for-bit reproducibility
or Authenticode signing.

### Cutting a release

On a separate branch, update only the application version in Cargo.toml and
refresh Cargo.lock without updating dependency versions (for example, run
`cargo check` without `--locked` once, inspect the lockfile diff, then run
`cargo test --locked`). Do not use `cargo update` to perform a routine version
bump. Supported release versions are X.Y.Z or X.Y.Z-alpha.N / beta.N / rc.N
with numeric components in the Windows 16-bit range. The packaging script
reads the version from locked Cargo metadata and generates the Windows resource
file; CI uses that same version for BUILD-INFO.txt and the release tag. The
existing published release is never overwritten. Review the PR and merge it
only when ready to publish. Verify the resulting release and its provenance.

## Architecture

| Module | Responsibility |
| --- | --- |
| `engine` | Persistent enable/toggle, manual attack initiation, focus/movement/timeout cancellation, cue debounce |
| `profile` | Exact Python-compatible SHA-256 fingerprints and validated JSON |
| `settings` | All combat thresholds, preferences, overlay positioning |
| `calibration` | In-memory cursor-only samples and labels |
| `platform/native` | Win32 foreground checks, GDI cursor capture, named mutex, SendInput |
| `platform/gui` | Native Windows control panel, calibration and session lifecycle |
| `platform/storage` | Local settings/profile, atomic replacement |
| `platform/overlay` | Optional non-activating layered indicator |

The polling timer targets roughly 60 Hz. Windows scheduling and message
processing can delay sampling; it is not real-time. A fresh flame must be
confirmed twice after at least two clear frames. There is a minimum 240 ms
cooldown, a per-chain limit of 8 clicks, 5-second inactivity timeout, and a
45-second maximum chain duration. Before each real click the foreground
window, pointer position and manual controls are checked again. The game is identified by its executable basename, foreground window and
process ID, not a cryptographic identity check. A small focus race is still possible. "Clicked" means the OS accepted the input
events, not guaranteed game acceptance.

## First-preview validation checklist

- Automated Rust unit tests and Windows build must pass before publishing.
- Launch standalone executable with no Python installation.
- Confirm dry run detects the flame; verify no generated clicks in dry run.
- Verify live combos, different sword styles, repeated enemies, movement,
  manual cancels, focus loss and fresh clicks on refocus.
- Verify F8/F12, alternative keys, sounds, windowed indicator and exit.
- Record/label/save a custom profile and restart.
- Test keyboard navigation, high DPI and screen readers.
- Inspect binary dependencies and checksum.

Passing CI verifies compilation and synthetic tests, **not gameplay**. This
preview is unsigned and is not an official CD PROJEKT RED product.
Licensed under MIT; no Witcher assets or personal recordings are distributed.

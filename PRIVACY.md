# Privacy policy — Witcher 1 Combo Assist (Rust edition)

Last updated: 26 December 2026

## Scope

This policy describes the standalone Rust Windows application maintained by Adrian Moroz. It does not cover the separate Python edition or third-party websites.

## Information processed locally

- Foreground window, game process identification, cursor position and relevant keyboard and mouse button states are checked to control assistance and prevent unintended clicks. The application is not intended to record typed text or general keyboard activity.
- Cursor images are rendered independently using Windows APIs for combat cue recognition. The application does not capture the surrounding desktop or game screen.
- Optional calibration holds raw cursor samples and labels in memory until cleared or the application closes. Saved calibration profiles contain SHA-256 image fingerprints rather than raw images.
- Activity messages are displayed in the control panel and can be copied by the user. They are not automatically uploaded.

## Local storage and retention

Preferences and optional calibration profiles are stored in `settings.json` and `cursor-profile.json` under `%LOCALAPPDATA%\Witcher1ComboAssist\Rust\`. These files remain until replaced or deleted. Temporary files may be created during local saves. No account is required.

## Network access and sharing

The application does not implement telemetry, advertising, remote services or automatic transmission of user information. The maintainer does not receive application usage data. Windows, antivirus software and other installed software may independently process information according to their own settings and policies.

## Your choices and deletion

Calibration is optional. To remove local application data, close the application and delete `%LOCALAPPDATA%\Witcher1ComboAssist\Rust\`. To uninstall, also delete the executable. Deleting the local directory resets preferences and custom calibration. Copies of information you manually share or save elsewhere are not removed by these steps.

## Third-party services and support

GitHub and Nexus Mods are separate services with their own privacy policies. Downloading files, submitting reports or participating in discussions on those services may involve processing by those providers. Information voluntarily included in public issues may be visible to others; avoid posting personal information or sensitive diagnostic details.

## Contact and changes

For privacy questions, contact the maintainer through the [project repository](https://github.com/AdrianMoroz/witcher1-combo-assist). Avoid sharing sensitive information in public issues. Changes to this policy will be published in this file with an updated date.

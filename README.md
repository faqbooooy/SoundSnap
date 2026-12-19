# SoundSnap

**English** · [Русский](README.ru.md)

<img src="src/soundsnap.png" alt="SoundSnap logo" width="48" height="48">

SoundSnap is a lightweight Windows utility for switching between speakers, headphones, and other audio outputs with one click in the system tray or a global keyboard shortcut. Pick which devices to cycle through and keep every other output available for manual selection.

## Download

Download **SoundSnap.exe** from the [latest release](https://github.com/faqbooooy/SoundSnap/releases/latest) and run it. The app is built for Windows x64 and requires no installer. Each release also includes `SHA256SUMS.txt`; the executable is unsigned. If you don't see the icon, check the hidden icons in the Windows system tray.

## Controls

| Action | Result |
| --- | --- |
| Left-click the tray icon | Switch to the next output in your quick-switch list |
| `Ctrl + Alt + F9` | Switch outputs with the default shortcut. You can change it in Settings |
| Hover over the tray icon | Show the current output |
| Scroll while hovering | Adjust the volume and show the level as a percentage |
| Middle-click the tray icon | Mute or unmute the current output |
| Right-click → **Output devices** | Open the device and volume panel |

After switching outputs or changing the volume, the tray notification stays visible for about 1.5 seconds even if the pointer leaves the icon.

In **Output**, click a device to use it immediately. Check the devices you want to cycle through with the tray icon or keyboard shortcut. Unchecked devices remain available for manual selection. The bottom button shows the next output and your shortcut.

SoundSnap remembers the volume for each output. When switching through the app, it applies the saved level to the destination before routing audio there. If the level cannot be applied, SoundSnap keeps the current output.

## Mixer and audio profiles

Open **Mixer** from the panel or tray menu. Select an output at the top, then search for an app to adjust its volume or mute it. Expand a group to adjust individual sessions. Choose **Save as profile** to keep the mix.

Open **Profiles** and choose **Create profile** or **+ New**. Click a profile to activate it or use the pencil to edit it. Use **Test profile** to try your changes before saving.

Under **Sound**, choose an output, set the volume and its limit, and decide what happens if the device disconnects. Under **Apps**, click **Add apps** to choose running or popular apps, browse for an EXE, or use **Copy from mixer**.

Under **Automation**, assign a shortcut or choose an app that activates the profile while running. If several rules match, the highest priority wins. Enable **Restore sound after closing** to restore the previous output and levels when the last matching rule ends.

Profile rules apply at the app level. If an app has multiple audio sessions, the profile applies the same level to all of them.

## Settings and updates

Click the gear to open **Settings**. Choose English, Russian, or automatic language selection. Automatic mode uses Russian for Russian Windows and English otherwise.

Settings include light, dark, and system themes, separate shortcuts for switching outputs and muting audio, and optional startup with Windows. Preferences and profiles are stored in `settings.json` and `profiles.dat` under `%APPDATA%\SoftAudioSwitch`. Device choices and volume levels are stored in the current user's Windows registry. Moving the EXE to another PC does not transfer these settings.

To update, select **Exit** from the tray menu and replace the EXE in the same folder. If startup is enabled and you want to move the EXE, turn startup off before moving it and re-enable it from the new location.

## Build from source

SoundSnap is written in Rust and uses native Windows APIs. See [BUILD.md](BUILD.md) for build commands and the output path.

<div align="center">
  <img src="assets/orbit-logo.png" width="136" height="136" alt="Orbit logo">
  <h1>Orbit</h1>
  <p><strong>Control your Windows desktop with a gamepad.</strong></p>
  <p>
    <a href="https://github.com/pryth07/projectmousecontroller/releases"><img alt="Download Orbit for Windows x64" src="https://img.shields.io/badge/Download_Orbit-Windows_x64-ff918c?style=for-the-badge&amp;labelColor=433777&amp;logo=github&amp;logoColor=white"></a>
  </p>
  <p><a href="https://github.com/pryth07/projectmousecontroller/releases/tag/v0.1.1-beta">What’s new in v0.1.1-beta</a> · Download the Windows x64 ZIP under <strong>Assets</strong>.</p>
  <p>
    <a href="https://github.com/pryth07/projectmousecontroller/releases"><img alt="Latest version including pre-releases" src="https://img.shields.io/github/v/release/pryth07/projectmousecontroller?include_prereleases&amp;sort=date&amp;label=version&amp;style=flat-square&amp;color=b9559b"></a>
    <a href="https://github.com/pryth07/projectmousecontroller/releases"><img alt="Total downloads" src="https://img.shields.io/github/downloads/pryth07/projectmousecontroller/total?style=flat-square&amp;color=ff918c"></a>
    <img alt="Platform Windows" src="https://img.shields.io/badge/Windows-XInput-433777?style=flat-square">
    <img alt="Built with Rust" src="https://img.shields.io/badge/Rust-2021-ff918c?style=flat-square&amp;logo=rust">
    <img alt="UI powered by egui" src="https://img.shields.io/badge/UI-egui-b9559b?style=flat-square">
  </p>
  <p>
    <a href="#quick-start">Quick start</a> ·
    <a href="#default-controls">Controls</a> ·
    <a href="#radial-menu">Radial menu</a> ·
    <a href="#virtual-keyboard">Keyboard</a> ·
    <a href="#build-from-source">Build</a>
  </p>
</div>

Move the pointer with the left stick, scroll with the right, and hold **LB + RB** to bring up a shortcut wheel beside the pointer. Orbit lets you switch windows, type a search, and run macros from the same XInput controller.

## Features

| | What you can do |
| --- | --- |
| [Game detection](#game-detection) | Pause desktop controls when you focus a game and manage exceptions per game. |
| [Windows integration](#system-tray-and-startup) | Keep Orbit running in the tray or start it when you sign in. |
| [Button mapping](#customize-your-controls) | Assign mouse clicks, shortcuts, and macros. Hold a Shift button to access a second set of actions. |
| [Radial menu](#radial-menu) | Choose from eight actions with the right stick or use a three-button shortcut. |
| [Virtual keyboard](#virtual-keyboard) | Type into the focused app with the D-pad or left stick. Hold Backspace to repeat. |
| [Overlays and themes](#overlays-and-themes) | Keep a compact button guide on screen and customize the color palette, keyboard, and wheel. |
| [Battery tracking](#controller-battery) | Read the Windows battery report or calibrate an estimate using connected time. |
| [Portable profiles](#profiles-and-local-files) | Export your setup to JSON and review a profile before applying it. |

## Quick start

1. Connect a controller that Windows recognizes as an XInput device.
2. Extract the ZIP to a writable folder and launch `Orbit.exe`. Follow the setup wizard or skip it to explore on your own. If you downloaded the source code, [build the app first](#build-from-source).
3. Open **Controls** and press a few buttons. Check the connection status at the bottom of the window. **Simulation** means the preview is showing sample input.
4. Select a button on the controller diagram, choose an action, and click the corresponding **Apply** button.
5. Click **Save settings**. You can minimize the main window and keep using your mappings and overlays.

To revisit the tutorial, open **Settings → Replay setup wizard**. To replay just the 3D intro, choose **Settings → Back in Orbit → Play**.

To try the default controls, open a web page. Hold **RT** for finer pointer control, press **A** to open a link, then press **B** to go back.

## System tray and startup

In **Settings → Windows integration**, both switches take effect immediately for your Windows account and stay separate from controller profiles.

- **Close to system tray** is on by default. Closing the window keeps controller input and overlays running. Click the tray icon or launch Orbit again to reopen the window. Right-click the icon and choose **Exit Orbit** to quit.
- **Run at startup** is off by default. Enable it to start Orbit when you sign in. Orbit starts in the tray if Close to system tray is enabled. Otherwise, the main window opens.

## Game detection

The **Now Playing** banner stays beside Orbit. Focus a game to start a session. Click the title to see elapsed time, adjust that game's rules or open **Games**. Click the mapping indicator to disable or re-enable desktop input for this run.

Orbit uses Windows APIs to identify the foreground executable. It checks your rules and matches executable names and path suffixes against a local index of [Discord's detectable applications](https://discord.com/api/v10/applications/detectable). Steam manifests and built-in titles provide offline fallback. No Discord installation, login or API key is required. By default, focusing a recognized game pauses desktop mapping and hides the HUD and link prompts. Alt+Tab keeps the session visible and restores desktop input once you release the buttons and center both sticks.

- Use **Games → Add executable** for non-Steam games or to exclude a false positive. Choose the game itself instead of its launcher.
- Fullscreen detection is optional. It can also match fullscreen video players.
- Toggle **Detect games automatically** to stop or resume detection. Manual exclusions take priority over automatic matches.
- Orbit saves rules in `games.json` and refreshes `discord-games.json` weekly while detection is enabled. **Refresh game database** updates the catalog and rescans Steam. Failed downloads leave the last valid database intact.
- Matching happens locally. Orbit requests artwork from Discord's CDN by app ID and image hash and caches it in `game-art/`. Disable **Download artwork from Discord** to use cached images, Steam artwork or theme colors only.

## Default controls

| Controller | Desktop action |
| --- | --- |
| Left stick | Move the pointer |
| Right stick | Scroll vertically and horizontally |
| A | Left-click. Hold and move the pointer to drag |
| RB or right stick click (RS) | Right-click |
| Left stick click (LS) | Middle-click |
| B / Y | Go back / forward in the browser |
| X | Alt + Tab. Hold X and use the D-pad to select a window |
| D-pad | Arrow keys |
| LB | Hold Ctrl |
| LT / RT | Double pointer speed (2×) / enter precision mode (0.5×) |
| Select / View | Esc |
| Start / Menu | Win + D to show or hide the desktop |

### Three-button shortcuts

Hold **LB + RB**, then press a third button. The shortcut runs as soon as you press that button. Customize these shortcuts in **Radial → Combo Buttons**.

| Combination | Default action |
| --- | --- |
| LB + RB + A | Ctrl + W to close the current tab or document |
| LB + RB + B | Alt + F4 to close the active window |
| LB + RB + Y | Ctrl + Shift + T to reopen a closed tab |
| LB + RB + Select | Show or hide the controller HUD |

## Customize your controls

### Button mappings, Shift Layer, and macros

In **Controls**, assign a mouse action, keyboard shortcut, macro, or system command to a button or combination. You can customize the label shown on the HUD and the progress ring that appears when you hold a button.

Enable **Shift Layer** and choose a controller button to act as Shift. You can then give the same button two actions. For example, keep **A** as left-click and assign **Shift + A** to copy selected text. Release the Shift button to return to the primary mappings.

In **Macros**, combine key taps, key presses and releases, mouse clicks, and delays measured in milliseconds. Set a repeat count or enable **Hold to Loop** to repeat the sequence while you hold the button.

### Radial menu

The eight slices in **Radial → Analog Wheel** start empty. Select a slice in the preview and assign an action. Each slice has its own mapping, independent of the three-button shortcuts.

1. Hold **LB + RB** until the wheel appears and the controller vibrates briefly.
2. Point the right stick toward a slice. The center of the wheel shows the selected action.
3. Release either bumper to run the action once. To cancel, center the stick before releasing a bumper.

An **Empty** slice does nothing. Using a three-button shortcut cancels the wheel selection for that gesture.

The wheel defaults to **50% size** and **70% background opacity**. Text and outlines stay fully opaque as you adjust the background.

### Virtual keyboard

Open **Settings → Virtual keyboard** and select **Assign keyboard to LB + RB + X**. This option appears when the combination is available and Analog Wheel is enabled. To choose another shortcut, use **Speed / System → Virtual keyboard** in **Controls** or **System → Virtual keyboard** in **Radial**.

Focus a text field in the destination app, then open the keyboard with your shortcut.

| Controller | Keyboard action |
| --- | --- |
| D-pad / left stick | Move the selection |
| A | Press the selected key |
| X | Backspace. Hold to delete repeatedly |
| Y | Toggle Shift |
| RB / LB | Space / Tab |
| LT / RT | Move the text cursor left / right |
| Start | Enter |
| B | Close the keyboard and resume desktop controls |

In **Overlay → Virtual keyboard**, adjust the size, vertical position, background opacity, key animations, controller hints, and Backspace repeat interval. A shorter interval deletes characters faster.

## Overlays and themes

**Appearance → Interface size** defaults to **Auto**, which adjusts the main UI as you resize or maximize Orbit. Choose **90%**, **100%**, **115%**, **130%**, or **150%** for a fixed scale, then click **Save settings**. Orbit temporarily limits larger presets in small windows to keep navigation accessible. Overlay sizes are independent.

Use **Overlay → Controller HUD** to position the button list and customize the prompt that appears when the pointer hovers over a link. The HUD sits above the taskbar by default. Set the horizontal position to **0%** and the vertical position to **100%** to place it in the bottom-left corner over the taskbar. The HUD and link prompt have independent size and background opacity controls.

| HUD mode | What you see |
| --- | --- |
| Full | All buttons and combinations |
| Compact | Pressed buttons and active combinations |
| Adaptive | Mapped buttons and combinations matching the buttons you hold |
| Auto Hide | The HUD disappears after the idle period you choose |
| On Demand | The HUD appears while you hold a chosen button. That button also runs its assigned action |

In **Appearance**, choose **Vice Sunset**, **Monochrome**, or **Add custom theme**. Enter HEX colors for Base, Surface, Accent, and Text. The Tonal, Analogous, and Complementary suggestions use the last color you edited. Name the preset, click **Apply preset**, then save your settings. The theme applies to the main window, radial menu, and virtual keyboard.

## Controller battery

Choose a source in **Settings → Controller battery**.

| Source | How it works |
| --- | --- |
| Estimate | Shows an approximate charge such as `~75%` based on connected time. Adjust the initial 26-hour estimate under **Full charge runtime** |
| Windows | Reads XInput or Windows Gaming Input. Some USB receivers always report 100% |

The timer counts connected time while the app is running, including idle time. It pauses when the physical controller disconnects or the app closes. Simulated input adds no time.

### Calibrate using the low-battery LED

1. After a full charge, click **Fully charged · Reset to 100%**.
2. When the low-battery LED first starts blinking, click **LED blinking · Calibrate**. The app treats this point as 15% remaining and recalculates the runtime of a full charge.
3. Reset again after the next full charge. The app keeps the calibrated runtime.

Enable **Low battery alert** to get a notification when the estimate reaches 15% or Windows reports a low battery. Battery history is stored per XInput slot. Controllers that use the same slot share its history.

## Updates and rollback

Click the installed version in the lower-left corner. **Stable** lists stable releases only. **Beta** includes pre-releases as well. Orbit checks GitHub at launch and every six hours while running. Select **Check for updates** to refresh manually.

Choose **Update** or open **Other versions** to select a specific version by channel and download size. Save pending settings first. Orbit only downloads a build after you confirm. It checks the ZIP against the SHA-256 digest from GitHub, replaces the executable in its current folder, and restarts. Keep this folder writable.

The previous executable is saved as `Orbit.exe.previous`. If Orbit fails to restart, close it and restore that file as `Orbit.exe`. Export your profile before rolling back, since older versions may not understand newer settings or include the updater.

## Profiles and local files

In **Settings → Controller profile**, select **Export profile** to save your mappings, Shift Layer, macros, wheel, overlays, themes, and input settings as JSON.

To restore a profile, select **Import profile**, review the summary, then click **Apply profile**. This replaces your current settings, including unsaved edits. Click **Save settings** to keep the imported profile after restarting the app.

Orbit reads files from its **working directory**. If you see different settings when switching between `cargo run` and opening the executable directly, check which directory each launch uses.

| File | Contents |
| --- | --- |
| `settings.json` | Active configuration. The app creates this file on first launch if needed |
| `battery-history.json` | Battery source, connected time, calibration, and notification preferences. Saved automatically outside exported profiles |
| `update-channel.txt` | Stable or Beta preference, stored separately from profiles |

## Build from source

On Windows, install [Rust and Cargo](https://www.rust-lang.org/tools/install) with the MSVC toolchain. Install Visual Studio Build Tools with the **Desktop development with C++** workload and the Windows SDK.

Clone the repository and build Orbit in PowerShell. If you already have a checkout, run the last two commands from its root.

```powershell
git clone https://github.com/pryth07/projectmousecontroller.git
cd projectmousecontroller
cargo build --release --locked
.\target\release\Orbit.exe
```

## Development and testing

| Command | Purpose |
| --- | --- |
| `cargo run` | Start the app in debug mode |
| `cargo run -- --demo` | Preview the interface with simulated input |
| `cargo run -- --overlay-only` | Run the overlays and controller mappings without the settings window |
| `cargo test --locked` | Run automated tests |
| `cargo test probe_connected_battery -- --ignored --nocapture` | Read the battery report from a connected physical controller |

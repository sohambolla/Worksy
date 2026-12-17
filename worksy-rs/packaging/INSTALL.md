# Installing Worksy on Arch Linux (Omarchy)

## 1. Vulkan driver

Worksy draws with Vulkan. Install the driver for your GPU (the package asks for one as
`vulkan-driver` if none is installed):

| GPU | Package |
|---|---|
| AMD | `vulkan-radeon` |
| Intel | `vulkan-intel` |
| NVIDIA | `nvidia-utils` (with the matching `nvidia`/`nvidia-open` kernel module) |

```bash
sudo pacman -S --needed vulkan-radeon   # or vulkan-intel / nvidia-utils
```

`worksy doctor` prints a `vulkan` line with the GPUs it found, or why it found none.

## 2. Build and install the package

```bash
sudo pacman -S --needed base-devel git
git clone https://github.com/sohambolla/Worksy.git
cd Worksy/worksy-rs/packaging
makepkg -si
```

This builds the release tagged in the PKGBUILD (`v1.0.0`) from GitHub and installs:

- `/usr/bin/worksy`
- `/usr/share/applications/worksy.desktop` (Worksy shows in the app launcher)
- `/usr/share/icons/hicolor/scalable/apps/worksy.svg`

To update to a later release, run `git pull` in the `Worksy` folder, then `makepkg -si` again in
`worksy-rs/packaging`. The PKGBUILD names the release it builds.

## 3. Bring your data over from Windows

1. **Close Worksy on Windows first.** The old app keeps the database in memory and rewrites the
   whole file when it saves, so a copy made while it runs can be stale or half-written. Check the
   tray and Task Manager: no `Worksy` process may be left.
2. On Windows, open `%APPDATA%\Worksy` in Explorer (paste it into the address bar). Copy the whole
   folder: `worksy.sqlite` and `backups\`.
3. Move the folder to Linux (USB stick, `scp`, shared folder), for example to `~/Worksy-windows`.
4. Run:

   ```bash
   worksy migrate --from ~/Worksy-windows
   ```

   `--from` takes the copied folder or the `worksy.sqlite` inside it. The source is only read,
   never changed. The data goes to `~/.local/share/worksy` (pass `--data-dir` for another place).
   Migrate checks integrity, foreign keys and the schema version, refuses to overwrite existing
   Linux data unless you add `--force` (which backs it up first), copies `backups\` and prints a
   row count per table.
5. Compare the row counts with the old app, then start Worksy from the launcher and log in with
   your usual admin password.

Keep the Windows folder until you have checked your data on Linux.

## Health check and backups

```bash
worksy doctor   # integrity, foreign keys, schema version, Vulkan
worksy backup   # on-demand backup into ~/.local/share/worksy/backups (keeps 10)
```

Worksy also backs up its database every time it starts.

## Restore a backup

Close Worksy, then:

```bash
worksy restore ~/.local/share/worksy/backups/auto-2026-12-01T09-00-00-000Z.sqlite
```

Restore refuses while Worksy is running, and refuses a corrupt, non-Worksy or newer-version file
without touching your data. It checks integrity, foreign keys and the schema, saves the current
database as `backups/pre-replace-<time>.sqlite` (never deleted automatically), swaps the backup in
and prints a row count per table. To undo a restore, restore that `pre-replace-` file.

## Hyprland

The window's Wayland app id (Hyprland `class`) is `worksy`, and the desktop entry's
`StartupWMClass` matches it. Worksy is built without Rune's client-side title bar
(`wayland-csd-title` off), so it looks like other native apps: tiled or floating, the window shows
only Hyprland's border, no title bar.

No window rule is needed. If you want Worksy to always open floating at its default size, add this
to `~/.config/hypr/hyprland.lua` (Omarchy, Hyprland 0.56 Lua config):

```lua
o.window("^worksy$", { float = true, center = true, size = { 1280, 800 } })
```

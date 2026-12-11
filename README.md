# RentecSnow

A snow overlay for Microslop/X11 plebians. Snowflakes drift down across your screen, get pushed around by the wind, and pile
up on top of your windows and at the bottom of the screen.

<p align="center"><img src="assets/demo.webp" width="360" alt="RentecSnow on a Windows desktop: snow falls, settles on top of two windows and drops off when one of them closes"></p>

RentecSnow is a fork of [hyprsnow](https://github.com/spinualexandru/hyprsnow) by Alex Spînu with a native Windows
version added. The Hyprland version is still in here and works as before.

## Install

On Windows, open PowerShell and paste this:

```powershell
irm https://raw.githubusercontent.com/RentecDerek/RentecSnow/main/install.ps1 | iex
```

That is all. Merry Christmas! (the snow keeps falling after you close the terminal)

The command downloads the ready-made `rentecsnow.exe` from the latest
[release](https://github.com/RentecDerek/RentecSnow/releases/latest), puts it in `%LOCALAPPDATA%\Programs\RentecSnow`
and starts it. It takes a few seconds and needs no administrator rights, no WSL and no other software. Run it again
to update. You need Windows 10 (version 1703 or newer) or Windows 11 on a 64-bit PC.

A snowflake icon appears in the notification area, possibly under the `^` overflow arrow. Right-click it to pause the
snow, make it start with Windows, open the settings, or quit.

### From WSL, built from source

If you live in WSL, this builds the program from the current source instead of downloading it:

```bash
curl -fsSL https://raw.githubusercontent.com/RentecDerek/RentecSnow/main/install.sh | bash
```

It downloads this repository into `~/.local/share/rentecsnow`, builds `rentecsnow.exe`, installs it in the same place
as above and starts it. Whatever is missing for the build it sets up first: Rust (through rustup, into your home
directory), and a C compiler and the Windows cross-compiler through your package manager, which may ask for your sudo
password. The first install takes a few minutes and about 2 GB of disk, most of it Rust. Run it again to update; that
takes seconds.

It also adds a `RentecSnow` command to `~/.local/bin`, see [Everyday use](#everyday-use). If your shell does not find
it, open a new terminal or call it as `~/.local/bin/RentecSnow`.

### From a clone

If you would rather have the source in front of you, in WSL:

```bash
git clone https://github.com/RentecDerek/RentecSnow.git
cd RentecSnow
make install
./RentecSnow
```

`make install` does the same build and install from your checkout, and `./RentecSnow` is the same command as above.

On Linux with Hyprland the last two ways build and install the Hyprland version, see [Hyprland](#hyprland). X11 is
not supported.

### Everyday use

| Command                         | What it does                                              |
|---------------------------------|-----------------------------------------------------------|
| `RentecSnow`                    | Start the snow in the background.                         |
| `RentecSnow stop`               | Stop it.                                                  |
| `RentecSnow restart`            | Stop it and start it again.                               |
| `RentecSnow status`             | Say whether it is running.                                |
| `RentecSnow autostart on`       | Start it every time you sign in to Windows. `off` undoes. |
| `RentecSnow --intensity 8`      | Start it with [options](#options).                        |
| `RentecSnow uninstall`          | Stop it and remove it again.                              |

From a clone these are `./RentecSnow`, `./RentecSnow stop` and so on.

These come with the WSL installs. However you installed it, the tray icon does the same, and so does the program
itself: `rentecsnow.exe --quit` stops it, `rentecsnow.exe --start-with-windows on` makes it start when you sign in.

To remove a PowerShell install, quit it from the tray icon and delete `%LOCALAPPDATA%\Programs\RentecSnow`.

## What it does

- **Depth.** Far flakes are small, dim and slow. Near ones are large and bright, and a few pass close enough to be out
  of focus. Larger flakes are drawn as six-armed crystals that turn as they fall.
- **Wind.** Each flake flutters on its own, and all of them follow gusts that sweep across the screen and small eddies
  that make them wander. You can add a steady wind on top.
- **Accumulation.** Snow builds up on the top edge of every visible window, on the taskbar and on the ground. It slumps
  when it gets too steep, melts slowly, and falls off when the window moves or closes. Set `window_collision = false`
  to let the snow fall past windows and only pile up on the ground.
- **Pointer.** Flakes steer around the mouse pointer, and sweeping the pointer through lying snow knocks it off.
- **In front or behind.** `layer = "overlay"`, the default, snows in front of your windows. `layer = "background"`
  keeps the snow on the desktop behind them, where it still settles on top of each window. On Hyprland,
  `layer = "both"` shows distant flakes behind windows and nearby flakes in front.
- **Monitors.** Every monitor gets its own snow, at its own scale. Monitors can be plugged in and out while it runs.
- **Quiet when it should be.** The snow fades out on a monitor that shows a fullscreen window and comes back
  afterwards. On Windows it also stops drawing while the screen is locked or the display is off.
- **Out of the way.** Clicks go straight through the snow to whatever is underneath.

## Settings

Every setting lives in one small Lua file that returns a table:

- **Windows:** `%APPDATA%\RentecSnow\rentecsnow.lua`. Pick `Settings...` from the tray icon and it opens in Notepad
  with every option listed.
- **Hyprland:** `~/.config/hypr/hyprsnow.lua`, the same file hyprsnow reads.

```lua
return {
    intensity = 5,
    wind = 15.0,
    color = "#eaf4ff",
    pile_height = 12.0,
}
```

All keys are optional, and missing keys use the defaults listed under [Options](#options). Save the file and the snow
changes right away. If the file has a mistake, the previous settings stay in effect; on Windows a notification says
what is wrong, on Hyprland the error is printed.

The file is plain Lua, so you can use variables, loops, `os.getenv`, and so on. Command line options override the
file, and keep overriding it after a reload.

### Options

Every option can be set in the config file, and most have a command line flag. The flag is the config key with dashes,
for example `pile_height` is `--pile-height`.

| Config key           | Flag                      | Default     | Description                                                                             |
|----------------------|---------------------------|-------------|-----------------------------------------------------------------------------------------|
| `intensity`          | `--intensity <1-10>`      | `3`         | How much snow. The number of flakes also scales with the size of the monitor.           |
| `size_min`           | `--size-min <float>`      | `2.0`       | Radius of the smallest flakes, in pixels.                                               |
| `size_max`           | `--size-max <float>`      | `5.0`       | Radius of the largest flakes, in pixels.                                                |
| `speed_min`          | `--speed-min <float>`     | `30.0`      | Fall speed of the slowest flakes, in pixels/second.                                     |
| `speed_max`          | `--speed-max <float>`     | `80.0`      | Fall speed of the fastest flakes, in pixels/second.                                     |
| `drift`              | `--drift <float>`         | `20.0`      | Side to side flutter of each flake. 0 = none, 30 = strong.                              |
| `wind`               | `--wind <float>`          | `0.0`       | Steady wind in pixels/second. Positive blows right, negative left.                      |
| `gusts`              | `--gusts <float>`         | `1.0`       | Strength of the gusts that come and go. 0 = none.                                       |
| `turbulence`         | `--turbulence <float>`    | `1.0`       | Strength of the small eddies that make flakes wander. 0 = none.                         |
| `depth`              | `--depth <0-1>`           | `1.0`       | Depth effect. 0 makes all flakes equally bright and sharp.                              |
| `crystals`           | `--no-crystals`           | `true`      | Draw larger flakes as crystals. Off draws every flake as a dot.                         |
| `color`              | `--color <hex>`           | `"#ffffff"` | Color of the snow.                                                                      |
| `max_opacity`        | `--max-opacity <0-1>`     | `1.0`       | Opacity of the brightest flakes. 0.0 = invisible, 1.0 = solid.                          |
| `pile_height`        | `--pile-height <float>`   | `12.0`      | How high snow piles up on a window, in pixels. 0 turns accumulation off.                |
| `melt_time`          | `--melt-time <seconds>`   | `300.0`     | How long lying snow takes to melt. Lower values keep the piles thinner.                 |
| `window_collision`   | `--no-window-collision`   | `true`      | Let snow land on windows. Off, it falls past them and only settles on the ground.       |
| `cursor`             | `--no-cursor`             | `true`      | Let the mouse pointer push flakes around and knock snow off.                            |
| `cursor_radius`      |                           | `80.0`      | How far from the pointer flakes react, in pixels.                                       |
| `fps`                | `--fps <int>`             | `60`        | Frames per second. 0 follows the refresh rate of the monitor.                           |
| `layer`              | `--layer <name>`          | `"overlay"` | `overlay` or `top` in front, `bottom` or `background` behind, `both` on both sides (Hyprland only). |
| `show_on_fullscreen` | `--show-on-fullscreen`    | `false`     | Keep snowing over fullscreen windows.                                                   |
| `monitors`           | `--monitor <name...>`     | all         | Only snow on these monitors: `{ "DISPLAY1" }` on Windows, `{ "DP-1" }` on Hyprland.     |
| `image_paths`        | `--image-path <path...>`  | none        | Images to use as snowflakes instead of the built-in ones. Use a transparent background. |

### Some looks to try

```lua
-- A calm night: slow, sparse, no wind
return { intensity = 2, speed_max = 50, gusts = 0, turbulence = 0.5 }
```

```lua
-- A blizzard
return { intensity = 10, wind = 220, gusts = 2, speed_min = 60, speed_max = 140, pile_height = 20 }
```

```lua
-- The old flat look: plain dots, no wind, nothing piles up
return { depth = 0, crystals = false, gusts = 0, turbulence = 0, pile_height = 0, cursor = false }
```

## Windows notes

- **Monitors.** `monitors` takes Windows display names such as `{ "DISPLAY1" }`, or positions counted from the left
  such as `{ "2" }`.
- **Taskbar.** Snow settles on top of the taskbar. An auto-hiding taskbar slides up over the snow on the ground.
- **Just the program.** `rentecsnow.exe` is a normal Windows program with no dependencies. You can also download it
  from the [releases](https://github.com/RentecDerek/RentecSnow/releases/latest) page and double-click it.
  `rentecsnow.exe --help` lists the options.
- **Tested on** Windows 11 with one monitor at 100% scaling. More than one monitor, scaled displays and Windows 10
  should work but have not been tried yet.

## Hyprland

`make install` builds with Cargo and copies `rentecsnow` to `~/.local/bin`. It installs Rust if you have none. You
also need `libxkbcommon` (`libxkbcommon` on Arch, `libxkbcommon-dev` on Debian/Ubuntu). To start it with Hyprland, add
`exec-once = rentecsnow` to your autostart.

It reads the monitors and windows from Hyprland's IPC sockets. It reacts to Hyprland's events, and also checks a few
times a second, so it keeps up when you drag or resize a window with the mouse. The ledge on each window follows your
`general:border_size` and `decoration:rounding`.

On a Wayland compositor other than Hyprland it still snows on the active output and piles snow at the bottom of the
screen, as long as the compositor supports the layer shell protocol. There are no window ledges, no pointer effects and
no fullscreen detection there.

## Performance

The whole overlay is redrawn every frame, so it is never free. Lower `fps` to trade smoothness for battery.

- **Windows:** on a 1440x2560 monitor at the default intensity, about 6% of one CPU core at 60 fps and about 3% at
  30 fps, measured on an Intel Core 7 240H with integrated graphics.
- **Hyprland:** on a 2560x1600 laptop panel at 60 fps, about 7% of one CPU core. 30 fps uses a little over half of
  that.

GPU and compositor time are outside these measurements, and battery impact has not been measured.

## Building it yourself

`make install` does all of this for you. By hand, the Windows program is cross-built in WSL or on Linux:

```bash
curl https://sh.rustup.rs -sSf | sh
rustup target add x86_64-pc-windows-gnu
sudo apt install gcc gcc-mingw-w64-x86-64     # or: sudo pacman -S gcc mingw-w64-gcc
cargo build --release --target x86_64-pc-windows-gnu
```

The result is `target/x86_64-pc-windows-gnu/release/rentecsnow.exe`. `make build` does the same without installing.

For Hyprland, `cargo build --release` gives `target/release/rentecsnow`.

## License

MIT (duh), like hyprsnow. See [LICENSE](LICENSE).

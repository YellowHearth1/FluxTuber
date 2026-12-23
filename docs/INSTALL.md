# Installing FluxTuber

Pick one of three ways.

- **Arch or Artix package.** Easiest on Arch, Artix, EndeavourOS, Manjaro and similar systems.
- **Docker or Podman.** Any Linux that already has one of them.
- **System service.** A home server or VPS where FluxTuber runs for everyone all the time.

Then open <http://127.0.0.1:7878/>. OBS link: <http://127.0.0.1:7878/overlay>.

## Arch or Artix package

Clone the repository first. Then:

```sh
git clone https://github.com/YellowHearth1/fluxtuber.git
cd fluxtuber/packaging/arch
makepkg -si
```

`makepkg` offers to install `rust` (it provides `cargo`) if it is missing. Building takes a few
minutes. It makes two packages and installs both: `fluxtuber` (the program that draws the
overlay) and `fluxtuber-studio` (the settings window). On a server without a screen, install
only the first: `makepkg -s`, then `sudo pacman -U fluxtuber-0.0.1-1-*.pkg.tar.zst`.

Open **FluxTuber** from the applications menu (or run `fluxtuber-studio`). The window starts
`fluxtuber` by itself when it is not running. For the file chooser button in the avatar editor,
install `zenity` (or `kdialog` on KDE); without it, drag pictures onto the window.

To start FluxTuber by itself, tick "Start FluxTuber when I log in" on the Settings page of the
window. It works on KDE Plasma, GNOME, Xfce, LXQt, Cinnamon, MATE and other desktops with any init
system (dinit, OpenRC, runit, s6, systemd). From a terminal: `fluxtuber autostart on`, and
`fluxtuber autostart off` to stop it.

A second copy started by mistake says the port is in use; the first one keeps working.

## Docker or Podman

From `packaging/container` in the repository:

```sh
docker compose up -d --build      # or: podman-compose up -d --build
```

Avatars and settings live in the volume `fluxtuber_fluxtuber-data` and survive updates. The page
opens from this computer only (`127.0.0.1`). Keep `127.0.0.1` in `compose.yaml`: there are no
passwords yet, so anyone who can open the page can change every avatar.

Docker starts the container again after a reboot if the Docker service is enabled (Artix with
dinit: `sudo dinitctl enable dockerd`). Podman without systemd does not: run
`podman start fluxtuber` after a reboot.

The "start when I log in" switch is hidden in a container; Docker or Podman starts it there.

## System service

The package also installs services for dinit, OpenRC and systemd. They run FluxTuber as its own
`fluxtuber` user with data in `/var/lib/fluxtuber`.

```sh
sudo dinitctl enable fluxtuber          # dinit
sudo rc-update add fluxtuber default    # OpenRC
sudo rc-service fluxtuber start
sudo systemctl enable --now fluxtuber   # systemd
```

The service listens on `127.0.0.1:7878` only. Open and moderated modes are not ready, so reach the
control page from another computer through SSH: `ssh -L 7878:127.0.0.1:7878 your-server`, then
open <http://127.0.0.1:7878/> locally.

## Without packages

```sh
cargo build --release -p fluxtuber-server
./target/release/fluxtuber
```

## Moving to another computer

In the FluxTuber window, page "Settings", "Save a copy" saves one `.fluxtuber-backup` file with
the list of people, reward rules, the Fluxer address, every avatar and every effect
(`http://127.0.0.1:7878/api/backup` gives the same file). Passwords and keys are never in it:
connect Twitch, SyrnykCast and Fluxer again on the new computer.

On the new computer, stop FluxTuber and run:

```sh
fluxtuber restore settings.fluxtuber-backup
```

Add the same `--data-dir` as the service uses when FluxTuber runs as a service. Files in the
backup replace the ones with the same names; everything else stays.

## Removing it

1. Turn autostart off: `fluxtuber autostart off` (or untick it on the page).
2. `sudo pacman -R fluxtuber`, or `docker compose down` in `packaging/container`.
3. Your avatars stay in `~/.local/share/fluxtuber` (containers: the volume
   `fluxtuber_fluxtuber-data`). Delete them only if you are sure:
   `rm -r ~/.local/share/fluxtuber` or `docker volume rm fluxtuber_fluxtuber-data`.

# Kaze 風

A desktop environment for Linux, written in Rust. The compositor is built on [Smithay](https://github.com/Smithay/smithay) and the shell on GTK4.

It's the desktop of **[Kaze OS](https://github.com/fersegv/kaze-os)**, an image-based Fedora (bootc) I'm building alongside it, with its own installer and first-boot setup.

![Kaze desktop](docs/capturas/escritorio.jpg)

| Installer | First-boot setup | Start menu |
|---|---|---|
| ![Installer](docs/capturas/instalador.jpg) | ![First-boot setup](docs/capturas/bienvenida.jpg) | ![Start menu](docs/capturas/menu.jpg) |

## What's in it

- **kaze-compositor**: the Wayland compositor. Windows, animations, input, screen locking.
- **kaze-shell**: taskbar, start menu, desktop widgets, notifications, control center, settings, the first-boot setup and the installer.
- **kaze-archivos**: file manager.
- **kaze-portal**: file picker and dark mode for Flatpak apps.
- **kaze-ui** and **kaze-ipc**: shared widgets and icons, and the JSON protocol the compositor and shell talk over.

The UI is in Spanish for now (the first-boot setup speaks 9 languages).

## Try it

The easiest way is Kaze OS: boot the ISO from a USB stick and it installs offline in a few minutes. There's no public ISO download yet; you can build one from the kaze-os repo's GitHub Actions.

To run it nested inside your current desktop:

```bash
git clone https://github.com/fersegv/kaze-desktop
cd kaze-desktop
./kaze.sh
```

You'll need Rust plus the dev packages for gtk4, gtk4-layer-shell, libseat, libinput and mesa gbm.

## Status

It works and installs on real hardware, but it's early. Known issues:

- Slow on old hardware (2-core CPU + spinning disk)
- The login screen is still Plasma's, so Plasma is in the base image for now
- Settings is missing display, mouse/touchpad, printers and updates
- The installer takes the whole disk. No dual boot or disk encryption yet, UEFI only
- NVIDIA drivers come in a separate image the system switches to by itself. New and barely tested
- Some KDE apps can show odd colors when you switch light/dark with them open

Found something else? Open an issue and attach `~/.local/state/kaze/sesion.log` if you can.

## About

I'm a web dev who wanted to see how a whole desktop fits together. AI helps me with the boring parts.

Development notes (in Spanish): [docs/desarrollo.md](docs/desarrollo.md)

MIT licensed. The compositor started from Smithay's *smallvil* example (see `LICENSE-smithay.txt`).

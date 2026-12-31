# SculptWerks

Sculpt 3D forms and hand them off: a digital sculpting application for Linux. Rough a
form out with clay and build brushes under pen pressure and tilt, add fine detail on a
multiresolution stack, turn it into a printable solid, then hand it off to Blender, a
slicer or the rest of the suite. Export to OBJ, STL, glTF and 3MF; sculpt layers hand
off to Blender as shape keys. Open the native glTF; import OBJ, STL, glTF and 3MF.

**Version:** 1.0.0 — Wednesday 23 December 2026
**Flatpak ID:** `io.github.archerprojects.SculptWerks`
**Platform:** Linux (Flatpak) · Wayland and X11 · x86_64
**Developer:** archerprojects — <archer.projects@proton.me> · GitHub [@archerprojects](https://github.com/archerprojects)
**Licence:** GPL-3.0-or-later (see [`LICENSE`](LICENSE) and [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md))

---

## Screenshots

*Modifiers:*

![Modifiers](screenshots/sculptwerks1.png)

*Sculpt:*

![Sculpt](screenshots/sculptwerks2.png)

*Volume:*

![Volume](screenshots/sculptwerks3.png)

---

## Install

SculptWerks is currently released **on GitHub only**: it is not on Flathub. Each release on the
[releases page](https://github.com/archerprojects/sculptwerks/releases) has a `.flatpak`
file that is **not self-contained**. It requires the *runtime*: **freedesktop 26.08 runtime**,
that is supplied from Flathub.

> [!IMPORTANT]
> **Install with the commands below. Don't use Software Manager or any other app store
> or Flatpak manager.** They install it system-wide, and an older copy in your home
> installation keeps starting instead. The commands use `--user`, which puts SculptWerks
> in your own home installation.

### Required runtimes

SculptWerks requires the following runtimes to be installed on your system:

- [`org.freedesktop.Platform//26.08`](https://freedesktop-sdk.io/)
- [`org.freedesktop.Platform.GL.default//26.08`](https://gitlab.com/freedesktop-sdk/freedesktop-sdk) (installed with the runtime)
- NVIDIA cards: [`org.freedesktop.Platform.GL.nvidia`](https://github.com/flathub/org.freedesktop.Platform.GL.nvidia), matching your driver (installed with the runtime)

**1. Flatpak and the Flathub remote (once per machine).** Linux Mint and Fedora already
have Flatpak; on Ubuntu or Debian, first run `sudo apt install flatpak` (other systems:
[Flatpak setup](https://flatpak.org/setup/)). Then add Flathub, where the runtime comes
from ([Flathub's repository file](https://dl.flathub.org/repo/flathub.flatpakrepo)):

```bash
flatpak remote-add --if-not-exists --user flathub https://dl.flathub.org/repo/flathub.flatpakrepo
```

**2. The runtime (once per machine).** `org.freedesktop.Platform//26.08`, from the
[freedesktop SDK project](https://freedesktop-sdk.io/) (see also Flatpak's
[list of runtimes](https://docs.flatpak.org/en/latest/available-runtimes.html)): about
283 MB to download, 724 MB installed. Flatpak also fetches its graphics and language
extensions with it, including the driver extension that matches your graphics card.

```bash
flatpak install -y --user flathub org.freedesktop.Platform//26.08
```

**3. SculptWerks (to install, and to update).**

> [!TIP]
> Download the `.flatpak` file (for example `SculptWerks-1.0.0-x86_64.flatpak`)
> from the **Assets** list at the bottom of the latest release:
> https://github.com/archerprojects/sculptwerks/releases/latest
>
> Your browser saves it to your **Downloads** folder. Then paste the command below. It
> installs the newest SculptWerks file in Downloads into your home installation; you
> don't need to change folder or type the version.

```bash
flatpak install -y --user --reinstall "$(ls -t ~/Downloads/SculptWerks-*-x86_64.flatpak | head -1)"
```

**4. Run.** Open **SculptWerks** from the Graphics menu, or:

```bash
flatpak run io.github.archerprojects.SculptWerks
```

### Update

Download the new `.flatpak` from the latest release and paste the step 3 command again.
It replaces the copy in your home installation. Your settings and keymaps are kept: they
live in `~/.var/app/io.github.archerprojects.SculptWerks/`, outside the app, and
installing never touches them. Your models are wherever you saved them.
If it says "This version … is already installed", you already have the latest release.
The runtime (steps 1 and 2) is not needed again.

### If an older version keeps starting

A copy installed system-wide (for example by Software Manager) never starts while a copy
sits in your home installation. Download the latest release and paste the step 3 command:
the copy it puts in your home installation is the one that starts. To see every copy:

```bash
flatpak list --app --columns=application,version,installation | grep -i sculptwerks
```

### Uninstall

Remove every copy (your settings in `~/.var/app/` are kept unless you delete them):

```bash
flatpak uninstall --user io.github.archerprojects.SculptWerks
flatpak uninstall --system io.github.archerprojects.SculptWerks
```

The second line asks for your password, and says nothing is installed if there is no
system-wide copy.

---

## Build from source (developers only, not needed to install)

SculptWerks is written in Rust (winit, wgpu and egui). It builds with Rust 1.95 or newer;
[rustup](https://rustup.rs/) installs a toolchain. `--locked` builds exactly the crate
versions in `Cargo.lock`.

```bash
cargo run -p sculptwerks                           # run while developing
cargo build --workspace --release --locked         # release build: target/release/sculptwerks
cargo test --workspace --locked                    # the tests
```

To build the Flatpak bundle yourself you need **flatpak** and **flatpak-builder**, and
the freedesktop **SDK 26.08** with its **Rust extension**:

```bash
flatpak install flathub org.freedesktop.Platform//26.08 org.freedesktop.Sdk//26.08 org.freedesktop.Sdk.Extension.rust-stable//26.08
```

Then, from the repository folder (regenerate `cargo-sources.json` first whenever
`Cargo.lock`'s external crates change, with `flatpak-cargo-generator.py` from
[flatpak-builder-tools](https://github.com/flatpak/flatpak-builder-tools)):

```bash
python3 flatpak-cargo-generator.py Cargo.lock -o packaging/flatpak/cargo-sources.json
flatpak-builder --install-deps-from=flathub --force-clean --repo=repo build-dir packaging/flatpak/io.github.archerprojects.SculptWerks.yml
flatpak build-bundle repo SculptWerks-1.0.0-x86_64.flatpak io.github.archerprojects.SculptWerks --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo
```

---

## Credits & Licensing

SculptWerks is free software under the GNU General Public License, version 3 or later
([`LICENSE`](LICENSE)). The licences of the crates it is built from are in
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

SculptWerks reads and writes glTF for handoff to Blender and other tools; it is not
affiliated with or endorsed by the Blender Foundation.

---

*End README.md — version 1.0.0 — Wednesday 23 December 2026*

# superapp
Celaut, an Android application to use Celaut services without intermediaries - Celaut node implementation

## Linux (Ubuntu 24.04 or later)

Each release has a `.deb` for `amd64` and one for `arm64`, with their SHA-256 in `SHA256SUMS`.
Download the file for your computer (`dpkg --print-architecture` says which), check it, and
install it:

```sh
sha256sum --check --ignore-missing SHA256SUMS
sudo apt install ./superapp-<version>-linux-<arch>.deb
```

Then open Celaut from the applications, or run `superapp`. The app does not update itself on
Linux: install the `.deb` of the new release the same way. To remove it: `sudo apt remove superapp`.
See `docs/linux.md` for what is different on Linux and how to build the `.deb`.

## Themes

You can add palettes to the app with a theme: a `.zip` file with a `theme.json`, and images
if you want them (a picture behind the home scene, an animation in the place of the rocket, a
frame round the cards). Import it in Settings › Display › Import a theme. See
`docs/themes.md` for the format, and `docs/themes/example/` for an example.

## Licence

GPL-3.0-only. See `LICENSE` and `NOTICE.md` (it also keeps the MIT notice of Argus, from which Celaut is forked).

## Nodo contract (submodule)

`third_party/nodo` is a git submodule of [celaut-project/nodo](https://github.com/celaut-project/nodo),
on the `dev` branch for now (it will move to `stable`). It is the reference for the descriptors
(`third_party/nodo/contract/descriptors`): superapp is one more node of the network and does not copy them.
The submodule is pinned to one commit, so a change in nodo does not reach superapp until
someone runs `git submodule update --remote third_party/nodo` and commits the bump.

    git clone --recurse-submodules <url>        # a new clone
    git submodule update --init                 # an existing clone

`celaut.proto` and `buffer.proto` stay copied in `rust/crates/celaut-proto/protos/` (the commit is in `SOURCE`).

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

## Nodo contract

[Nodo](https://github.com/celaut-project/nodo) is the only source of the contract. Superapp holds
copies of some of its files: the `.proto` files in `rust/crates/celaut-proto/protos/` and five
descriptors in `rust/crates/celaut-wire/contract/`. Do not edit them by hand.

The file `contract.lock` names one commit of nodo and lists the files and directories to copy.
A rule ends with `/` on both paths when it is a directory. A directory is a mirror: the script
deletes the files that nodo does not have there. The script `scripts/sync_contract.py` needs only
Python 3. It downloads the commit from GitHub and writes the files. The files stay committed,
because the Android and iOS builds cannot download at build time.

    python3 scripts/sync_contract.py check                    # change nothing; exit 1 if a file differs
    python3 scripts/sync_contract.py sync --commit <40 hex>   # move the pin and write the files

A line `patch = file commit` of `contract.lock` names a diff that the script applies to the copied files, for a
change that Superapp needs before nodo has it. The diff is for that commit of nodo: after a new pin the script
refuses it. Now `nodo-784.patch` adds the `bibliography` fields of nodo#784: delete
the line and the file when the pinned commit has them.

After a new pin, run `cargo run -p gen-protos` in `rust/` and commit the generated code. CI runs
the check.

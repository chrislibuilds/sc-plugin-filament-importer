# SolidCraft Filament Library

A [SolidCraft](https://github.com/tangency-labs/solidcraft) plugin for 3D-printing filaments as
materials: search a filament catalog, keep your own library and apply filaments to bodies with
their colour and finish.

Built and tested headless with SolidCraft 0.76.0. The panel has not yet been tested by hand in the
app window.

## Features

- **Search** filaments from [filamentcolors.xyz](https://filamentcolors.xyz) and the
  [Open Filament Database](https://openfilamentdatabase.org) inside the plugin.
- **Library** of your own filaments: group, filter, edit, delete and add manually.
- **Looks** by finish: standard (PETG glossier than PLA), matte, silk, sparkle and translucent.

## Quick start

You need Docker and SolidCraft. No Rust installation is needed.

```sh
./sync.sh       # download the catalog to dist/catalog/
./package.sh    # build dist/filament-library.zip
```

Then, in SolidCraft:

1. Copy `dist/catalog` to a permanent folder outside `dist/`.
2. Open Preferences › Plugins › **Install plugin…** and pick `dist/filament-library.zip`.
3. Choose your permanent folder for **catalog** and click **Install**.
4. Open the panel: **Manage** tab › Plugins › *Filament library*.

Plugins have no network access, so the catalog is local files: `catalog.tsv`, `catalog-2.tsv`, ...
(each under SolidCraft's 1 MiB per-file read limit). To refresh them, run `./sync.sh` and replace
your folder's `catalog*` files with all of the new ones.

## Layout

| Path | Contents |
|---|---|
| `crates/core` | Catalog format, finish detection, looks and densities |
| `crates/plugin` | The plugin (Wasm component) |
| `crates/sync` | Catalog download tool |
| `plugin/` | Manifest, panel layout and plugin tests |
| `tools/` | Sync tool documentation |
| `docker/`, `build.sh` | Build environment |

## Development

```sh
./build.sh cargo test --workspace
./build.sh cargo clippy --workspace --all-targets -- -D warnings
./package.sh
CLI=/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli
$CLI plugin check dist/filament-library
$CLI plugin test dist/filament-library --require-cases
```

## More

- [plugin/README.md](plugin/README.md): usage, script entries and limits.
- [tools/README.md](tools/README.md): sync options.

## Data attribution

- Filament data from [filamentcolors.xyz](https://filamentcolors.xyz), licensed
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- Filament data from [Open Filament Database](https://openfilamentdatabase.org)
  ([MIT](https://github.com/SimplyPrint/open-filament-database/blob/main/LICENSE)). Missing or wrong
  filament? [Add it there](https://openfilamentdatabase.org).

The catalog is downloaded to your machine and is not part of this repository. `./sync.sh` writes
the credits and licence text beside it, in `CATALOG-LICENSE.txt`; keep that file with copies.

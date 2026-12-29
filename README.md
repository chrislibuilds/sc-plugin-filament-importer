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

## Install

The plugin needs two things: the plugin zip and a folder with the filament catalog. Plugins have
no network access, so the catalog is local files.

### From a release

No Docker needed. Download both from the
[releases page](https://github.com/chrislibuilds/sc-plugin-filament-importer/releases):

- `filament-library-<version>.zip`: the plugin. Leave it zipped.
- `filament-catalog.zip`: the catalog. Unzip it into a permanent folder.

The catalog holds the filament data as of that release. A release without `filament-catalog.zip`
(v0.1.1 and earlier, or when a source was down during the build) needs the catalog from source.

### From source

You need Docker. No Rust installation is needed.

```sh
./sync.sh       # download the catalog to dist/catalog/
./package.sh    # build dist/filament-library.zip
```

Then copy `dist/catalog` to a permanent folder outside `dist/`.

### In SolidCraft

1. Open Preferences › Plugins › **Install plugin…** and pick the plugin zip.
2. Choose your catalog folder (the one holding `catalog.tsv`) for **catalog** and click **Install**.
3. Open the panel: **Manage** tab › Plugins › *Filament library*.

To update the plugin, install the newer zip the same way and check the folder.

### Refreshing the catalog

Replace all `catalog*` files in your folder with the new ones, from a newer release's
`filament-catalog.zip` or from `./sync.sh`. Don't mix old and new files: the catalog is split into
`catalog.tsv`, `catalog-2.tsv`, ... (each under SolidCraft's 1 MiB per-file read limit).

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

The catalog is not part of this repository; it is downloaded by `./sync.sh` or attached to a
release. The credits and licence text are beside it, in `CATALOG-LICENSE.txt`; keep that file with
copies.

# SolidCraft filament library plugin

Scope: import filaments with type and colour, and show finish differences (matte, silk, PETG
gloss, ...). See `README.md` for usage and layout.

## Build and test

- **Rust runs only in Docker.** Never install a toolchain on the host.
  `./build.sh <cmd>`, `./package.sh`, `./sync.sh`.
- Before reporting a change as done:
  ```sh
  ./build.sh cargo test --workspace --locked
  ./build.sh cargo clippy --workspace --all-targets --locked -- -D warnings
  ./package.sh
  CLI=/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli
  $CLI plugin check dist/filament-library
  $CLI plugin test dist/filament-library --require-cases
  ```
- Run headless experiments isolated (`--plugins-dir`, `SOLIDCRAFT_SETTINGS_DIR`,
  `SOLIDCRAFT_RECOVERY_DIR`), never against `~/Library/Application Support/SolidCraft`.

## SolidCraft limits that shape the design

- Plugins have **no network**. `sync.sh` writes the catalog; the plugin reads it from a granted folder.
- One file read is at most 1 MiB, so the catalog is split (`catalog.tsv`, `catalog-2.tsv`, ...,
  max 12). A missing middle part silently ends the search there.
- The user library lives in plugin user storage (64 KiB).
- Selected bodies are drawn in the highlight colour, so panel Apply deselects them.
- A changed `plugin.json` needs a reinstall with the catalog folder approved again.

## Sources

`./sync.sh` merges both into one catalog (about 20,000 filaments). One file per source in
`crates/sync/src/`, behind the trait in `source.rs`.

| | [filamentcolors.xyz](https://filamentcolors.xyz) | [Open Filament Database](https://openfilamentdatabase.org) |
|---|---|---|
| Size | about 3,400 | about 16,700 |
| Fetched from | `/api/swatch/`, paged, about 1 request/s | one `all.json.gz` download |
| Finish | guessed from type and colour names | from the database's `traits`, names as fallback |
| Catalog key | `filamentcolors:<swatch id>` | `openfilament:<from uuid>` (survives renames) |
| Licence | CC BY 4.0 | MIT |

- The same filament can appear once from each source, with slightly different colours. They are
  not merged.
- filamentcolors' version stamp only moves when a swatch is added: `--force` picks up corrections.
  Its maintainer pays for hosting, so don't sync in a loop.
- A failure in either source fails the whole sync and keeps the old catalog.
- Keep attribution in the panel, the READMEs and `CATALOG-LICENSE.txt`.
- Do not scrape 3dfilamentprofiles.com: no public API, bot protection, and its database is a
  protected compilation. Revisit only with the owner's permission.

## Release

Bump `version` in `plugin/plugin.json` and `crates/*/Cargo.toml` (then update `Cargo.lock`), commit,
and push a tag `vX.Y.Z` matching `plugin.json`. `.github/workflows/release.yml` publishes the
plugin zip and `filament-catalog.zip`, built by running `./sync.sh` during the release. The catalog
step may fail without blocking the release, so check that the asset is there.

## Parked

Finishing stages and layer-line rendering were removed on 2026-12-29, to be revisited. The old code
is in `.snapshots/` (local only, gitignored).

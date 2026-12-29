# `../sync.sh`: download the filament catalog

```sh
./sync.sh              # writes dist/catalog/catalog.tsv
./sync.sh --force      # download even if nothing changed
./sync.sh --out dist/other.tsv   # a path inside the repo
```

Builds and runs `crates/sync` in the Docker build container. Needs Docker only.

- Sources, both free and without a key:
  - <https://filamentcolors.xyz> (`/api/swatch/`), including unavailable swatches. CC BY 4.0.
  - [Open Filament Database](https://openfilamentdatabase.org) (`json/all.json.gz`, one ~3.7 MB
    download), including discontinued colours. MIT. Filament data from Open Filament Database
    (https://openfilamentdatabase.org).
- Requests are a second apart. Both sites are paid for by their maintainers: don't run it in a loop.
  A full sync takes a minute or two, mostly filamentcolors' pages.
- Output: `catalog.tsv`, `catalog-2.tsv`, ... (each under 1 MB, at most 12) with both sources mixed
  and sorted by maker, and `CATALOG-LICENSE.txt` with the credits and licence text. Left-over higher
  numbered files are removed.
- `catalog.tsv.version` remembers each source's version (filamentcolors' `db_last_modified`, the
  database's commit); if none changed, nothing is downloaded. filamentcolors' value only moves when
  a swatch is **added**, so use `--force` to pick up corrections or removals there.
- A failure of either source fails the run and keeps the old files. Malformed records are skipped
  and counted.
- Material names: `PLA`, `PETG`, `ABS / ASA`, `TPU / TPE`, `PCTG`, `PC`, `Nylon (PA)`, ...
  filamentcolors' `Exotics` group, and types without a parent, take the polymer from the type name;
  an unrecognised type keeps its own name.
- Finish: from the database's traits (`translucent`/`transparent`, `glitter`, `silk`, `matte`) where
  present, else guessed from the names. filamentcolors has no such field: always guessed.
- Open Filament Database colours are named "<product line> <colour>". Their key is
  `openfilament:` plus 16 hex digits of the database's `uuid`, which it keeps across renames.
- Another source: implement `Source` (`crates/sync/src/source.rs`) and add it to the list in
  `main.rs`.

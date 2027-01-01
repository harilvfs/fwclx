# fwclx website

Static landing page for fwclx.

## Preview

The target catalog is generated from `fwclx targets --json` during the site
build. Run the build once after changing target definitions so the local preview
has an up-to-date catalog:

```sh
sh site/build.sh
```

Then preview the source site:

```sh
python3 serve.py
```

Serves at `http://localhost:8000/`.

## Build

```sh
sh site/build.sh
```

Writes `site/targets.json` from the Rust target registry, then writes `site/dist/` with that catalog and stages `install.sh` as both `install` and `install.sh`, plus `scripts/try.sh` as both `try` and `try.sh`. GitHub Actions deploys it to `https://harilvfs.github.io/fwclx/`.

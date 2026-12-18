# fwclx website

Static landing page for fwclx.

## Preview

```sh
python3 serve.py
```

Serves at `http://localhost:8000/`.

## Build

```sh
sh site/build.sh
```

Writes `site/dist/` and stages `install.sh` as both `install` and `install.sh`, plus `scripts/try.sh` as both `try` and `try.sh`. GitHub Actions deploys it to `https://harilvfs.github.io/fwclx/`.

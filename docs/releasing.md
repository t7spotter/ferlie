# First GitHub release

Use a public GitHub repository with Actions enabled. For a fresh local checkout, initialize Git if needed. Replace `OWNER/REPOSITORY` with your repository. Add or adjust `origin` if you already have one.

```sh
git init -b main
git add .
git commit -m "Initial Ferlie release"
git remote add origin https://github.com/OWNER/REPOSITORY.git
git push -u origin main
```

After the **Checks** workflow passes, publish the version matching `Cargo.toml`.

```sh
git tag -a v0.1.0 -m "Ferlie 0.1.0"
git push origin v0.1.0
```

The tag workflow repeats checks, builds and exercises each release target, and publishes Linux and macOS binaries for x86_64 and ARM64 plus SHA-256 checksums. Linux uses statically linked musl targets. macOS uses the platform libraries and ships unsigned executable files. Checks are read-only. Only the publish job has write access to release contents.

For the official Ferlie repository, test the installer from a fresh user environment after the release is available.

```sh
curl -fsSL https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh | sh
"${XDG_BIN_HOME:-$HOME/.local/bin}/ferlie" --version
curl -fsSL https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh | sh -s -- --uninstall
```

For a fork, run `sh install.sh --repo OWNER/REPOSITORY` from its checkout. The installer uses the checksums published with the binaries to detect corrupt or mismatched downloads. Use `--version TAG` to pin a reviewed release.

For future releases, update the crate version and changelog, refresh the lockfile, run the checks, and push a matching annotated tag. To rerun a failed build, rerun the GitHub Actions workflow for that tag.

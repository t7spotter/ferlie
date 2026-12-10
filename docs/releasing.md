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

For the first published tag, test the installer from a fresh user environment.

```sh
curl -fsSLo install.sh https://raw.githubusercontent.com/OWNER/REPOSITORY/v0.1.0/install.sh
sh install.sh --repo OWNER/REPOSITORY --version v0.1.0
"${XDG_BIN_HOME:-$HOME/.local/bin}/ferlie" --version
sh install.sh --uninstall
```

The checksums detect corrupt or mismatched downloads. They come from the same GitHub release as the binaries. Pin a reviewed release tag when reproducibility matters.

For future releases, update the crate version and changelog, refresh the lockfile, run the checks, and push a matching annotated tag. To rerun a failed build, rerun the GitHub Actions workflow for that tag.

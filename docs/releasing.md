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

## Package managers

After the GitHub release exists, the same workflow repackages its verified binaries. Nothing is rebuilt. `packaging/render.py` reads the version from `Cargo.toml` and the checksums from the release, so no other file carries a version number.

| Channel | Job | Credential |
| --- | --- | --- |
| crates.io (`cargo binstall ferlie`) | `publish-crates` | Trusted Publisher, environment `crates-io` |
| PyPI (`pipx`, `uv`, `uvx`) | `publish-pypi` | Trusted Publisher, environment `pypi` |
| Homebrew tap `t7spotter/homebrew-ferlie` | `publish-homebrew` | `HOMEBREW_TAP_DEPLOY_KEY` in environment `homebrew`: the private half of a write deploy key on the tap repository only |
| AUR `ferlie-bin` (off until the repository variable `AUR_PUBLISH` is `true`) | `publish-aur` | `AUR_SSH_PRIVATE_KEY` in environment `aur`: a key used for this package only |
| mise | none | Reads the release assets directly: `mise use -g 'github:t7spotter/ferlie[bin=ferlie]'` |

Wheels, the formula, and the PKGBUILD are installed and run on real runners (and in Arch Linux) before anything is published. `verify-channels` and `verify-aur` then install the published packages the way users do. Every publishing job skips work that is already done, so rerunning the failed jobs finishes a partial release.

One-time setup for a new channel:

1. **crates.io.** Publish the first version by hand with `cargo publish`. Then add a Trusted Publisher in the crate settings: repository `t7spotter/ferlie`, workflow `release.yml`, environment `crates-io`.
2. **PyPI.** Before the first release, add a pending publisher for project `ferlie`: repository `t7spotter/ferlie`, workflow `release.yml`, environment `pypi`. The first upload creates the project.
3. **Homebrew and AUR.** Add the secrets above to their environments. Add the AUR key's public half to your AUR account.

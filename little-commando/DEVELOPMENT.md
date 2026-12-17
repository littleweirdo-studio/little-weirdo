# Development and releases

## Run from a repository checkout

From the repository root, run the application with Cargo:

```bash
cargo run -p little-commando
```

For prebuilt installation options and user controls, see the [README](README.md).

## Publishing a release

1. Update `little-commando/Cargo.toml` to the intended version. If the library version
   changes too, update the root `Cargo.toml` and the exact `little_weirdo` dependency
   version in the application manifest. Update and commit `Cargo.lock` as needed.
2. Merge the changes, including `.github/workflows/release.yml`, into the release commit.
   Run **Release Little Commando** manually from the Actions tab to build and test all
   targets without publishing; inspect the downloadable workflow artifacts.
3. Create and push a new tag matching the application version, for example:
   `git tag v0.1.6` followed by `git push origin v0.1.6`. Existing tags do not trigger
   the workflow retroactively.
4. Check the Actions run and the published release: verify all five archives, their
   checksums, and the link to the exact tagged source. Test the extracted application
   interactively with audio and, where available, MIDI on each supported platform.

The tag-triggered workflow creates a draft until every archive is uploaded, then
publishes it. If publication fails after the draft is created, inspect and remove or
finish that draft before retrying; the workflow will not overwrite an existing release.
ARM64 runners must be available to the repository. Releases with a prerelease version
suffix are marked as prereleases.

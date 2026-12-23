# Contributing

Thank you for helping. A report from a Cardputer ADV, which nobody here has tried, is worth as much as code.

## Ways to help

| You have | What helps |
| --- | --- |
| A Cardputer or a Cardputer ADV | A [device report](https://github.com/ossa-org/open-cardputer/issues/new?template=device.yml), also when everything works |
| An eye for screens | The simulator and the pictures in [docs/screens](docs/screens) |
| Another language | A look at the words in [crates/face/i18n](crates/face/i18n), or a new file there |
| An idea | An issue before the code, so nobody builds something that cannot be merged |

Questions and ideas are issues too. A vulnerability is not: follow [SECURITY.md](SECURITY.md).

## Setting up

You need [Rust](https://rustup.rs) and no device. This opens the screen in a window, with a made-up home:

```bash
cargo run -p open-cardputer-simulator
```

On Linux the window needs a few libraries. The [CI workflow](.github/workflows/ci.yml) has the line that installs them on Ubuntu. [Docker](https://docs.docker.com/get-docker/) is only for the firmware, and [firmware/README.md](firmware/README.md) says how to back up, build and flash a device.

## Before you share a log or a photo

Remove the name of your Wi-Fi, passwords, pairing codes, addresses and the names of people. Never attach a backup of a device: it can hold the password of your Wi-Fi.

## Making a change

1. Fork the repository and make a branch from `main`.
2. Read [ARCHITECTURE.md](ARCHITECTURE.md) for the part you change, and the rules in [AGENTS.md](AGENTS.md). They are the same for people and for coding agents.
3. Make the change with a test. A small pull request with one purpose is reviewed first.
4. Run the checks below.
5. Open a pull request and fill in the template.

A change of a screen needs new pictures, made with `cargo run -p open-cardputer-simulator -- shots`. The tests compare the face with them. A change of the firmware is best tried on a device. Say in the pull request when it was not.

A change that is hard to reverse, needs an account or a cloud, or goes against a record in [docs/decisions](docs/decisions/README.md) starts as an issue.

## Checks

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 -I scripts/licenses.py --check
```

For a change of the firmware, also these, in Docker:

```bash
scripts/build.sh --check
scripts/build.sh
scripts/build.sh --probe
scripts/check-no-probe.sh
```

The same checks run on every pull request. After a dependency changes, run `python3 -I scripts/licenses.py` and commit the result.

## Commits

Use a [conventional commit](https://www.conventionalcommits.org) subject, such as `fix(face): keep the search after a loss`. Say why in the body when the change does not show it.

## Coding agents

You may use one. You answer for what it wrote: read it, run it, and say in the pull request that you used it. An agent does not flash a device by itself.

## Licence of your contribution

Your contribution is licensed as the project is, under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) at the user's choice. There is no agreement to sign. Do not copy code, pictures or data from a project whose licence does not allow it.

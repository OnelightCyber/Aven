# Code signing policy

## Where things stand

Aven's installer carries no Windows code signature yet, which is why Windows
shows "Windows protected your PC" the first time it is opened: choose
**More info**, then **Run anyway**. A Windows signature costs money or a
published legal name; [SignPath Foundation](https://signpath.org/) signs open
source projects for free, in its own name, once a project is widely known.
Aven asked in November 2026 and will ask again when it is.

Until then, each release can still be checked:

- **Where it was built.** GitHub attests that the installer was built by this
  repository's [release workflow](../.github/workflows/release.yml), from the
  release's tag. With the [GitHub CLI](https://cli.github.com/):

  ```sh
  gh attestation verify Aven-Windows-x64-setup.exe --repo OnelightCyber/Aven
  ```

- **That it is the file published.** Each release lists the installer's
  SHA-256 in `SHA256SUMS`.
- **Updates.** An installed Aven only accepts an update signed with Aven's own
  update key (minisign), whose public half is built into the app.

## When SignPath signs Aven

Free code signing provided by [SignPath.io](https://about.signpath.io/),
certificate by [SignPath Foundation](https://signpath.org/), once Aven is
accepted. Two files of each Windows release are signed, and nothing else:

- `aven-desktop.exe`, the browser itself, before it goes into the installer;
- `Aven-Windows-x64-setup.exe`, the installer published on the
  [releases page](https://github.com/OnelightCyber/Aven/releases).

Both are built from this repository by the
[release workflow](../.github/workflows/release.yml), on GitHub-hosted runners,
from a version tag. SignPath checks that each file it signs comes from that
workflow and carries the product name `Aven` and the release's version. The
signing configuration SignPath applies is kept in
[`.signpath/artifact-configurations`](../.signpath/artifact-configurations).

The installer carries the NSIS plug-ins Tauri's installer uses, unchanged
and unsigned by this project: they are not Aven's code and this certificate
does not sign them. When WebView2 is missing, the installer downloads
Microsoft's own installer for it, signed by Microsoft.

## Team roles

| Role | Who |
|---|---|
| Committers and reviewers | [Members of OnelightCyber/Aven with write access](https://github.com/OnelightCyber/Aven/graphs/contributors) |
| Approvers | [OnelightCyber](https://github.com/OnelightCyber), the repository's owner |

Every change from someone who is not a committer goes through a pull request
reviewed by a committer. Every signing request is approved by hand by an
approver before SignPath signs anything. Everyone in these roles uses
multi-factor authentication on GitHub and on SignPath.

## Privacy

What Aven sends, where, and how to turn each one off: [PRIVACY.md](../PRIVACY.md).

## The updater's own signature

Aven signs each installer with its own update key (minisign), so that an
installed Aven only accepts updates published by this project. That signature
is checked by Aven itself and is separate from a Windows code signature.

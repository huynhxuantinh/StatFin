# Code signing policy

StatFin is preparing an application to the [SignPath Foundation](https://signpath.org/apply). Current builds are unsigned. No certificate or sponsorship has been granted.

## People and responsibilities

The repository owner [@huynhxuantinh](https://github.com/huynhxuantinh) maintains StatFin. The following roles are proposed for the initial signing team, subject to confirmation before enrollment.

- Author and committer — @huynhxuantinh maintains source code and build definitions.
- Reviewer — @huynhxuantinh reviews external contributions, including changes to dependencies, packaging and workflows.
- Signing approver — @huynhxuantinh checks the source revision, build provenance, artifact list and version before manually approving each release.

Everyone with access to source or signing controls must use multi-factor authentication on GitHub and SignPath. Signing access is restricted to named maintainers. Outside contributions require review. Report unexpected signatures or release discrepancies via [the project issue tracker](https://github.com/huynhxuantinh/StatFin/issues) without posting credentials or private data.

## Release process

The Windows workflow builds from the selected revision on a hosted runner, runs the test suite and records SHA-256 hashes of unsigned outputs. It has no signing credentials or permission to publish releases. The release approver must check the repository, commit, workflow and artifact metadata against the intended release.

After enrollment, signing must proceed from the application and helper binaries to the helper installer and finally the outer installer. Each container must include the verified signed inputs. An unsigned build cannot be converted into a fully signed release by signing the outer installer alone. Third-party libraries are excluded from project signing requests.

[Privacy policy](PRIVACY.md) · [Third-party components](THIRD-PARTY-NOTICES.md)

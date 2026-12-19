# Working on FluxTuber

Instructions for every agent and every person who works on this repository. How to build, test
and write code is in [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md);
run `sh scripts/check.sh` before every change.

## Never publish private details

This repository is public. Nothing in it — code, tests, defaults, documentation, examples,
screenshots, avatars and their metadata, commit messages, pull requests or issues — may name
anything private about the maintainer or contributors:

- real IP addresses, own domains, servers and host names, the home-network layout, routers and tunnels;
- hardware models of their computers (processor, graphics card, disk, laptop), the operating system
  build or kernel version of a real machine, user names and home folder paths;
- names, nicknames, e-mail addresses, schedules, family or health details, and private messages,
  quoted or retold.

Use placeholders such as `stream.example.ua`, `192.0.2.10` and `192.168.1.10`, and general wording
such as «a PC with an NVIDIA GPU». Private working notes stay in git-ignored files
(`CLAUDE.local.md`, `HANDOFF.md`, `.claude/`). Before every push, search the diff for such details.
If something private has reached a pushed commit, stop and tell the maintainer before pushing
anything else; never rewrite published history on your own.

## Credits and third-party names

- Every third-party code, asset, font or file format taken into the project is credited as its
  licence requires: an entry in `THIRD-PARTY-NOTICES.md` with the full licence text, the copyright
  next to the code, and a credit in the README.
- A file format that FluxTuber only reads, with a reader written from scratch, is listed in
  `THIRD-PARTY-NOTICES.md` as format compatibility; no code, pictures or sample files of that
  program are copied.
- Other projects are named only when their code or files are part of FluxTuber, when their licence
  requires it, or when they are a dependency, protocol, program or service that FluxTuber works
  with. No comparisons with other programs and no «inspired by» lines; projects whose code was not
  taken are not mentioned. The maintainer's own credits in the README stay.

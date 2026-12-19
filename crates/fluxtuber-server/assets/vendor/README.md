# Third-party files

## livekit-client.umd.js

The official LiveKit browser client, used by the OBS overlay to hear who speaks in the Fluxer
voice channel. Copied unchanged from the npm package.

| | |
|---|---|
| Package | `livekit-client` 2.26.3 |
| Licence | Apache-2.0 (`LICENSE-livekit-client`) |
| Source | https://registry.npmjs.org/livekit-client/-/livekit-client-2.26.3.tgz |
| npm integrity | `sha512-KCSbg8+TLPjTMmGRs2orkpnqigpRheJO6l/gBmhjYDfUj6owe2uRi8T9eRUdKpen4uQ5u/Qb+9sZ8ckEvtJ39g==` |
| File in the tarball | `package/dist/livekit-client.umd.js` |
| SHA-256 of this file | `d82d9d2075fd0b0dfb28d3f00f2e6149932f2f04289f00c29f0bbb18cc246eac` |

The file is loaded only when the overlay address has a voice key and the bot has a voice grant.
To update it: download the new tarball, check its integrity against the npm registry, copy the
file, update this table, and run `sh scripts/check.sh`.

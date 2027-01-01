# Security

Please do not report security problems in public issues. Use GitHub's private vulnerability
reporting for this repository ("Security" tab → "Report a vulnerability").

FluxTuber is alpha software. Its control API listens only on `127.0.0.1` and has no accounts,
so do not expose it to the internet; reach a server on another machine through SSH as
[docs/INSTALL.md](docs/INSTALL.md) explains. Friends come in through the public door, a listener
of its own behind your Caddy ([room guide](docs/guide/room.md)).

A web page on another site can make your browser send requests to `127.0.0.1` too. The control
API answers only to this computer's names and addresses (so a domain pointed at `127.0.0.1` is
refused), and it refuses every request that changes something, and every socket, whose `Origin`
is not its own address; the settings window and other programs send no `Origin`.

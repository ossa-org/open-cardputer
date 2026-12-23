# Security

## Reporting a vulnerability

Use [private vulnerability reporting](https://github.com/ossa-org/open-cardputer/security/advisories/new). Do not open an issue or a pull request for it.

Say what an attacker can do, what they need for it, and how to repeat it. Do not send a backup of your device: it can hold the password of your Wi-Fi and the key of the device.

You get an answer within a week. A fix is published together with an advisory that names you, unless you prefer not to be named.

## Supported versions

Only the newest version and `main` get fixes.

## What matters most

- A device that pairs with, or sends a token to, something that is not the home of the person
- A key, a token, a code or a Wi-Fi password in a log, in an error, or in what the test build sends
- A key or a nonce that somebody can guess
- An answer of a portal, or a name of a network, that does more than show wrong words
- An action that the level of the device does not allow

## Known and accepted

The flash of the device is not encrypted, so whoever holds it can read the Wi-Fi password and the key of the device over USB. The reason is in [docs/decisions/unencrypted-flash.md](docs/decisions/unencrypted-flash.md), and what to do with a lost device is in [firmware/README.md](firmware/README.md#storage).

Weaknesses of the portal belong to [Open Home](https://github.com/ossa-org/open-home).

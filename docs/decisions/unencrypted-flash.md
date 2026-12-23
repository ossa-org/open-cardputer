# Unencrypted flash

## Context

The device keeps the password of the Wi-Fi, its own key and the key of the home in flash. The ESP32-S3 can encrypt its flash, with a key that is burned into eFuses once and for good.

## Decision

The flash stays unencrypted. Nothing in this repository burns an eFuse, and `scripts/flash.sh` refuses an image that was built with flash encryption.

What limits the damage is on the other side: a device has a level of its own, and removing it in Open Home ends its access.

## Rejected

- **Encryption in development mode.** Whoever has the cable can still write a program of their own that reads everything.
- **Encryption in release mode with Secure Boot.** It protects the data, but it cannot be undone: the owner could never put back the factory program, or any other that this project did not sign.
- **A code to type at every start.** It would protect a key, but a remote has to be ready at once, and a short code is guessed quickly by who has the flash.

## Consequences

- Whoever holds the device can read the Wi-Fi password and the key of the device over USB.
- A lost device has to be removed in Open Home, and the password of the Wi-Fi changed.
- A device that is given away has to be erased first. [firmware/README.md](../../firmware/README.md#storage) says how.
